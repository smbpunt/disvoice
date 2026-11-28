//! Vie d'une connexion : TLS, WebSocket, authentification, puis échange de
//! messages jusqu'à la fermeture.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{ClientFrame, ErrorCode, ServerMessage, UserId};
use tokio::net::TcpStream;

use super::Context;
use super::dispatch::{Caller, dispatch};
use super::handshake::{self, Authenticated};
use super::transport::{Incoming, Ws, receive, send, websocket_config};
use crate::auth::login::effective_role;
use crate::throttle::{Throttle, ThrottlePolicy};

/// Délai pour établir TLS et WebSocket.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// Établit TLS puis WebSocket.
pub(crate) async fn open(context: &Context, tcp: TcpStream) -> Option<Ws> {
    let opening = async {
        let tls = context.tls.accept(tcp).await.ok()?;
        tokio_tungstenite::accept_async_with_config(tls, Some(websocket_config()))
            .await
            .ok()
    };
    tokio::time::timeout(OPEN_TIMEOUT, opening)
        .await
        .ok()
        .flatten()
}

/// Gère une connexion acceptée par la boucle d'écoute.
pub(crate) async fn handle(context: Arc<Context>, tcp: TcpStream, ip: IpAddr) {
    let Some(mut ws) = open(&context, tcp).await else {
        return;
    };
    if let Some(authenticated) = handshake::run(&context, &mut ws, ip).await {
        serve(&context, &mut ws, authenticated).await;
    }
    let _ = ws.close(None).await;
}

/// Refuse une connexion d'une adresse bloquée, avec une erreur typée.
pub(crate) async fn reject(context: Arc<Context>, tcp: TcpStream, error: ErrorCode) {
    let Some(mut ws) = open(&context, tcp).await else {
        return;
    };
    let _ = send(
        &mut ws,
        &ServerMessage::Error {
            request_id: None,
            error,
        },
    )
    .await;
    let _ = ws.close(None).await;
}

/// Traite une requête et rend la réponse : `ack` ou `error`.
async fn answer(context: &Context, caller: Caller, frame: ClientFrame) -> ServerMessage {
    let request_id = frame.request_id;
    match dispatch(context, caller, frame.message).await {
        Ok(()) => ServerMessage::Ack { request_id },
        Err(error) => ServerMessage::Error {
            request_id: Some(request_id),
            error,
        },
    }
}

/// Ce que la session sait de son utilisateur ; l'adresse locale de la
/// connexion TCP est celle par laquelle le client joint le serveur.
fn caller_of(context: &Context, ws: &Ws, session: &Authenticated) -> Caller {
    let local_ip = match ws.get_ref().get_ref().0.local_addr() {
        Ok(local) => local.ip(),
        Err(_) => context.config.network.bind_address,
    };
    Caller {
        user_id: session.user.user_id,
        role: session.user.role,
        history_floor: session.user.history_floor,
        serial: session.serial,
        local_ip,
    }
}

/// Anti-inondation : retarde la trame si la session dépasse sa cadence.
async fn slow_down(throttle: &mut Throttle, user_id: UserId) {
    let wait = throttle.admit(Instant::now());
    if !wait.is_zero() {
        tracing::debug!("utilisateur {user_id} ralenti de {} ms", wait.as_millis());
        tokio::time::sleep(wait).await;
    }
}

/// Boucle d'une session authentifiée.
async fn serve(context: &Context, ws: &mut Ws, mut session: Authenticated) {
    let user_id = session.user.user_id;
    let mut caller = caller_of(context, ws, &session);
    let config_admin = session.user.config_admin;
    let mut throttle = Throttle::new(ThrottlePolicy::SIGNALING, Instant::now());
    tracing::info!("{} connecté (utilisateur {user_id})", session.user.nickname);
    loop {
        tokio::select! {
            incoming = receive(ws) => {
                let reply = match incoming {
                    Incoming::Closed => break,
                    Incoming::Malformed => {
                        slow_down(&mut throttle, user_id).await;
                        Some(ServerMessage::Error {
                            request_id: None,
                            error: ErrorCode::MalformedMessage,
                        })
                    }
                    Incoming::Frame(frame) => {
                        slow_down(&mut throttle, user_id).await;
                        Some(answer(context, caller, frame).await)
                    }
                };
                if let Some(reply) = reply && send(ws, &reply).await.is_err() {
                    break;
                }
            }
            outgoing = session.outbox.recv() => {
                let Some(message) = outgoing else { break };
                if let ServerMessage::RoleChanged { user_id: changed, role } = &message
                    && *changed == user_id
                {
                    caller.role = effective_role(*role, config_admin);
                }
                let last = matches!(message, ServerMessage::Disconnected { .. });
                if send(ws, &message).await.is_err() || last {
                    break;
                }
            }
        }
    }
    let _ = context.voice.disconnect(caller.participant()).await;
    let _ = context.hub.leave(user_id, session.serial).await;
    tracing::info!(
        "{} déconnecté (utilisateur {user_id})",
        session.user.nickname
    );
}
