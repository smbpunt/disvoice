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
/// Period of the sweep of the abandoned uploads (F233); `begin_upload`
/// sweeps them too.
const EXPIRY_PERIOD: Duration = Duration::from_secs(60);

/// Accepts connections until the shutdown signal.
pub(crate) async fn run(
    listener: TcpListener,
    context: Arc<Context>,
    mut limiter: AttemptLimiter,
    mut attempts: mpsc::Receiver<AttemptEvent>,
    mut shutdown: oneshot::Receiver<()>,
) {
    let start = tokio::time::Instant::now() + EXPIRY_PERIOD;
    let mut expiry = tokio::time::interval_at(start, EXPIRY_PERIOD);
    loop {
        tokio::select! {
            // Attempts go before new connections: a
            // client that retries right away sees its failure already counted.
            biased;
            _ = &mut shutdown => break,
            Some(event) = attempts.recv() => record_attempt(&mut limiter, event, &context),
            _ = expiry.tick() => {
                let context = Arc::clone(&context);
                tokio::spawn(async move {
                    if let Err(error) = crate::files::expire(&context).await {
                        tracing::warn!("abandoned uploads not erased: {error:?}");
                    }
                });
            }
            accepted = listener.accept() => match accepted {
                Ok((tcp, address)) => {
                    let ip = address.ip();
                    let refusal = match limiter.check(ip, context.clock.now()) {
                        Ok(()) => None,
                        Err(blocked) => {
                            tracing::warn!("connection refused for {ip}: too many attempts");
                            Some(ErrorCode::TooManyAttempts {
                                retry_after_secs: blocked.retry_after_secs,
                            })
                        }
                    };
                    tokio::spawn(session::handle(Arc::clone(&context), tcp, ip, refusal));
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
