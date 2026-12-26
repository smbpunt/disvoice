//! TCP listening loop: applies the per-IP attempt limit and launches
//! one task per connection.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::ErrorCode;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

use super::session;
use super::{AttemptEvent, Context};
use crate::auth::limiter::{AttemptLimiter, LimiterPolicy};
use crate::cleanup::RetentionTask;

/// Pause after an accept error (e.g. too many open files).
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);
/// Period of the sweep of the abandoned uploads (F233); `begin_upload`
/// sweeps them too.
const EXPIRY_PERIOD: Duration = Duration::from_secs(60);

/// Per-IP limits of the attempts to enter.
pub(crate) struct Limiters {
    /// Failures of the members.
    members: AttemptLimiter,
    /// Every attempt of the music program: one set up wrong does not block
    /// the members of its address, and one that comes and goes without end
    /// does not make the server tell everyone each time.
    music: AttemptLimiter,
}

impl Default for Limiters {
    fn default() -> Self {
        Self {
            members: AttemptLimiter::new(LimiterPolicy::DEFAULT),
            music: AttemptLimiter::new(LimiterPolicy::MUSIC),
        }
    }
}

/// Accepts connections until the shutdown signal; runs the sweeps and the
/// retention task meanwhile (F258), stopped before the registry.
pub(crate) async fn run(
    listener: TcpListener,
    context: Arc<Context>,
    mut limiters: Limiters,
    mut attempts: mpsc::Receiver<AttemptEvent>,
    retention: RetentionTask,
    mut shutdown: oneshot::Receiver<()>,
) {
    let start = tokio::time::Instant::now() + EXPIRY_PERIOD;
    let mut expiry = tokio::time::interval_at(start, EXPIRY_PERIOD);
    let retention = retention.spawn(Arc::clone(&context));
    loop {
        tokio::select! {
            // Attempts go before new connections: a
            // client that retries right away sees its failure already counted.
            biased;
            _ = &mut shutdown => break,
            Some(event) = attempts.recv() => record_attempt(&mut limiters, event, &context),
            _ = expiry.tick() => spawn_expiry(&context),
            accepted = listener.accept() => match accepted {
                Ok((tcp, address)) => {
                    without_delay(&tcp);
                    let ip = address.ip();
                    let refusal = match limiters.members.check(ip, context.clock.now()) {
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
    context.music.stop();
    // The pass under way ends before the registry stops.
    retention.stop().await;
    if context.hub.shutdown().await.is_err() {
        tracing::warn!("registry already stopped");
    }
}

/// Sends each write at once (`TCP_NODELAY`): with Nagle's algorithm, a
/// small answer written after another waits for the delayed ack of the
/// client (40 ms on Linux). A failure only costs latency: logged.
fn without_delay(tcp: &TcpStream) {
    if let Err(error) = tcp.set_nodelay(true) {
        tracing::warn!("TCP_NODELAY not set: {error}");
    }
}

/// Erases the abandoned uploads, in the background.
fn spawn_expiry(context: &Arc<Context>) {
    let context = Arc::clone(context);
    tokio::spawn(async move {
        if let Err(error) = crate::files::expire(&context).await {
            tracing::warn!("abandoned uploads not erased: {error:?}");
        }
    });
}

fn record_attempt(limiters: &mut Limiters, event: AttemptEvent, context: &Context) {
    let limiter = &mut limiters.members;
    match event {
        AttemptEvent::Begin { ip, reply } => {
            let verdict = limiter
                .begin(ip, context.clock.now())
                .map_err(|blocked| blocked.retry_after_secs);
            // The session may have closed in the meantime.
            let _ = reply.send(verdict);
        }
        AttemptEvent::Music { ip, reply } => {
            let admitted = limiters.music.begin(ip, context.clock.now()).is_ok();
            // The connection may have closed in the meantime.
            let _ = reply.send(admitted);
        }
        AttemptEvent::Forgive { ip } => limiter.forgive(ip),
        AttemptEvent::Fail { ip } => limiter.record_failure(ip, context.clock.now()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_accepted_connection_sends_without_delay() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let client = tokio::net::TcpStream::connect(address);
        let (accepted, client) = tokio::join!(listener.accept(), client);
        let (tcp, _) = accepted.unwrap();
        assert!(!tcp.nodelay().unwrap(), "off by default");
        without_delay(&tcp);
        assert!(tcp.nodelay().unwrap());
        drop(client);
    }
}
