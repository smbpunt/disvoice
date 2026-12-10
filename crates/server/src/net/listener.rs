//! TCP listening loop: applies the per-IP attempt limit and launches
//! one task per connection.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::ErrorCode;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

use super::session;
use super::{AttemptEvent, Context};
use crate::auth::limiter::AttemptLimiter;

/// Pause after an accept error (e.g. too many open files).
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Accepts connections until the shutdown signal.
pub(crate) async fn run(
    listener: TcpListener,
    context: Arc<Context>,
    mut limiter: AttemptLimiter,
    mut attempts: mpsc::Receiver<AttemptEvent>,
    mut shutdown: oneshot::Receiver<()>,
) {
    loop {
        tokio::select! {
            // Attempts go before new connections: a
            // client that retries right away sees its failure already counted.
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
                            tracing::warn!("connection refused for {ip}: too many attempts");
                            let error = ErrorCode::TooManyAttempts {
                                retry_after_secs: blocked.retry_after_secs,
                            };
                            tokio::spawn(session::reject(Arc::clone(&context), tcp, ip, error));
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!("accept failed: {error}");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                }
            },
        }
    }
    if context.hub.shutdown().await.is_err() {
        tracing::warn!("registry already stopped");
    }
}

fn record_attempt(limiter: &mut AttemptLimiter, event: AttemptEvent, context: &Context) {
    match event {
        AttemptEvent::Begin { ip, reply } => {
            let verdict = limiter
                .begin(ip, context.clock.now())
                .map_err(|blocked| blocked.retry_after_secs);
            // The session may have closed in the meantime.
            let _ = reply.send(verdict);
        }
        AttemptEvent::Forgive { ip } => limiter.forgive(ip),
        AttemptEvent::Fail { ip } => limiter.record_failure(ip, context.clock.now()),
    }
}
