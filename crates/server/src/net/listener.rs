//! Boucle d'écoute TCP : applique la limite de tentatives par IP et lance
//! une tâche par connexion.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::ErrorCode;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

use super::session;
use super::{AttemptEvent, Context};
use crate::auth::limiter::AttemptLimiter;

/// Pause après une erreur d'acceptation (ex. trop de fichiers ouverts).
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Accepte les connexions jusqu'au signal d'arrêt.
pub(crate) async fn run(
    listener: TcpListener,
    context: Arc<Context>,
    mut limiter: AttemptLimiter,
    mut attempts: mpsc::Receiver<AttemptEvent>,
    mut shutdown: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            // Les tentatives passent avant les nouvelles connexions : un
            // client qui réessaie aussitôt voit son échec déjà compté.
            biased;
            _ = &mut shutdown => break,
            Some(event) = attempts.recv() => record_attempt(&mut limiter, event, &context),
            accepted = listener.accept() => match accepted {
                Ok((tcp, address)) => {
                    let ip = address.ip();
                    match limiter.check(ip, context.clock.now()) {
                        Ok(()) => {
                            tokio::spawn(session::handle(Arc::clone(&context), tcp, ip));
                        }
                        Err(blocked) => {
                            tracing::warn!("connexion refusée pour {ip} : trop de tentatives");
                            let error = ErrorCode::TooManyAttempts {
                                retry_after_secs: blocked.retry_after_secs,
                            };
                            tokio::spawn(session::reject(Arc::clone(&context), tcp, error));
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!("acceptation impossible : {error}");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                }
            },
        }
    }
    if context.hub.shutdown().await.is_err() {
        tracing::warn!("registre déjà arrêté");
    }
}

fn record_attempt(limiter: &mut AttemptLimiter, event: AttemptEvent, context: &Context) {
    match event {
        AttemptEvent::Begin { ip, reply } => {
            let verdict = limiter
                .begin(ip, context.clock.now())
                .map_err(|blocked| blocked.retry_after_secs);
            // La session a pu se fermer entre-temps.
            let _ = reply.send(verdict);
        }
        AttemptEvent::Forgive { ip } => limiter.forgive(ip),
        AttemptEvent::Fail { ip } => limiter.record_failure(ip, context.clock.now()),
    }
}
