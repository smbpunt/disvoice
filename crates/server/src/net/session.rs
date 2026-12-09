//! Vie d'une connexion : TLS, WebSocket, authentification, puis échange de
//! messages jusqu'à la fermeture.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientFrame, ClientMessage, ErrorCode, ServerMessage, UserId, VoiceLeaveReason,
};
use tokio::net::TcpStream;

use super::Context;
use super::dispatch::{Caller, dispatch};
use super::handshake::{self, Authenticated};
use super::transport::{Incoming, Ws, receive, send, websocket_config};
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

/// Traite une requête et rend la réponse : `ack` ou `error`. Après un
/// `ack`, le miroir est prévenu si la requête touche la configuration.
async fn answer(context: &Context, caller: Caller, frame: ClientFrame) -> ServerMessage {
    let request_id = frame.request_id;
    let changes_config = touches_config(&frame.message);
    match dispatch(context, caller, frame.message).await {
        Ok(()) => {
            if changes_config {
                context.mirror.notify();
            }
            ServerMessage::Ack { request_id }
        }
        Err(error) => ServerMessage::Error {
            request_id: Some(request_id),
            error,
        },
    }
}

/// La requête, si elle réussit, change-t-elle ce que décrit le fichier de
/// configuration (F80) ? Exhaustif : un nouveau message oblige à trancher.
fn touches_config(message: &ClientMessage) -> bool {
    match message {
        ClientMessage::RedeemAdminToken { .. }
        | ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetChannelShare { .. }
        | ClientMessage::SetChannelFormatting { .. }
        | ClientMessage::Ban { .. }
        | ClientMessage::Unban { .. }
        | ClientMessage::SetRole { .. }
        | ClientMessage::SetServerName { .. }
        | ClientMessage::ApplyConfig { .. } => true,
        // Le mot de passe n'est pas dans le fichier (F78) ; expulser ne
        // bannit pas ; les coupures de micro ne sont pas dans le fichier
        // (modération courante) ; le reste ne touche ni réglages, ni
        // admins, ni bannissements, ni disposition.
        ClientMessage::Auth { .. }
        | ClientMessage::SetServerPassword { .. }
        | ClientMessage::Kick { .. }
        | ClientMessage::GetConfig
        | ClientMessage::PlanConfig { .. }
        | ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SetSelfVoice { .. }
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. }
        | ClientMessage::SetSpeaking { .. }
        | ClientMessage::ServerMute { .. }
        | ClientMessage::MoveVoice { .. }
        | ClientMessage::RemoveFromVoice { .. }
        | ClientMessage::StartShare { .. }
        | ClientMessage::StopShare { .. }
        | ClientMessage::WatchShare { .. }
        | ClientMessage::UnwatchShare
        | ClientMessage::SendMessage { .. }
        | ClientMessage::EditMessage { .. }
        | ClientMessage::DeleteMessage { .. }
        | ClientMessage::FetchHistory { .. }
        | ClientMessage::MarkRead { .. }
        | ClientMessage::AddReaction { .. }
        | ClientMessage::RemoveReaction { .. }
        | ClientMessage::ClearReaction { .. }
        | ClientMessage::FetchReactors { .. }
        | ClientMessage::PinMessage { .. }
        | ClientMessage::UnpinMessage { .. }
        | ClientMessage::FetchPins { .. }
        | ClientMessage::SearchMessages { .. } => false,
    }
}

/// Ce que la session sait de son utilisateur ; l'adresse locale de la
/// connexion TCP est celle par laquelle le client joint le serveur.
fn caller_of(context: &Context, ws: &Ws, session: &Authenticated) -> Caller {
    let local_ip = match ws.get_ref().get_ref().0.local_addr() {
        Ok(local) => local.ip(),
        Err(_) => context.network.bind_address,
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
                    caller.role = *role;
                }
                let last = matches!(message, ServerMessage::Disconnected { .. });
                if send(ws, &message).await.is_err() || last {
                    break;
                }
            }
        }
    }
    end(context, caller, &session).await;
}

/// Fin d'une session : `voice_left` (`disconnected`) part avant
/// `user_disconnected`.
async fn end(context: &Context, caller: Caller, session: &Authenticated) {
    let _ = context
        .voice
        .disconnect(caller.participant(), VoiceLeaveReason::Disconnected)
        .await;
    let user_id = session.user.user_id;
    let _ = context.hub.leave(user_id, session.serial).await;
    tracing::info!(
        "{} déconnecté (utilisateur {user_id})",
        session.user.nickname
    );
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{CategoryName, ChannelId, ChannelName, MessageBody, ServerName};

    use super::*;

    #[test]
    fn only_configuration_requests_signal_the_mirror() {
        let channel_id = ChannelId::new(1).unwrap();
        let touching = [
            ClientMessage::CreateCategory {
                name: CategoryName::new("Jeux").unwrap(),
            },
            ClientMessage::RenameChannel {
                channel_id,
                name: ChannelName::new("x").unwrap(),
            },
            ClientMessage::SetServerName {
                name: ServerName::new("S").unwrap(),
            },
            ClientMessage::Unban {
                public_key: disvoice_protocol::PublicKey::from_bytes([1; 32]),
            },
            ClientMessage::SetChannelShare {
                channel_id,
                share: disvoice_protocol::SharePolicy::Admins,
            },
        ];
        assert!(touching.iter().all(touches_config));
        let silent = [
            ClientMessage::GetConfig,
            ClientMessage::LeaveVoice,
            ClientMessage::ServerMute {
                user_id: disvoice_protocol::UserId::new(2).unwrap(),
                state: disvoice_protocol::ServerMute::Muted,
            },
            ClientMessage::SendMessage {
                channel_id,
                body: MessageBody::new("bonjour").unwrap(),
                reply_to: None,
            },
        ];
        assert!(!silent.iter().any(touches_config));
    }
}
