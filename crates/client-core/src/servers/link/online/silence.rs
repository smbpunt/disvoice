//! Detection of a connection that went silent without closing: a ping at a
//! steady pace, and a delay for the server to send anything after it.

use std::time::{Duration, SystemTime};

use futures_util::FutureExt as _;
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at, sleep_until};

use super::Online;
use crate::servers::link::Keepalive;
use crate::servers::policy::Interruption;

/// Lateness from which a delay does not count: the computer slept or the
/// connection was busy, and nobody was listening to the server.
const LATE: Duration = Duration::from_secs(1);

/// An instant on two clocks: on macOS and Linux, the first one stops while
/// the computer sleeps, and only the time of day tells that it did.
#[derive(Clone, Copy)]
struct Moment {
    at: Instant,
    clock: SystemTime,
}

impl Moment {
    fn now() -> Self {
        Self {
            at: Instant::now(),
            clock: SystemTime::now(),
        }
    }

    /// Time since `earlier`, sleep included; a time of day set back counts
    /// for nothing.
    fn since(self, earlier: Self) -> Duration {
        let clock = self.clock.duration_since(earlier.clock);
        (self.at - earlier.at).max(clock.unwrap_or_default())
    }
}

/// Is the server silent? Pure rule, instants given: the delay starts at a
/// ping, is not pushed back by the next ones, and any frame received since
/// ends it.
struct Silence {
    timeout: Duration,
    /// First ping that no frame has followed.
    since: Option<Moment>,
}

impl Silence {
    fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            since: None,
        }
    }

    /// A ping leaves at `now`; the last frame came at `received`.
    fn pinged(&mut self, now: Moment, received: Instant) {
        self.heard(received);
        self.since.get_or_insert(now);
    }

    /// When to look again, if the delay runs.
    fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since.at + self.timeout)
    }

    /// Is the connection lost at `now`, the last frame having come at
    /// `received`? A deadline seen late gives the server a new delay.
    fn is_lost(&mut self, now: Moment, received: Instant) -> bool {
        self.heard(received);
        let Some(since) = self.since else {
            return false;
        };
        let waited = now.since(since);
        if waited > self.timeout + LATE {
            self.since = Some(now);
            return false;
        }
        waited >= self.timeout
    }

    fn heard(&mut self, received: Instant) {
        self.since = self.since.filter(|since| received < since.at);
    }
}

/// What [`Heartbeat::next`] waits for.
pub(super) enum Beat {
    /// Time to send a ping.
    Ping,
    /// The delay left to the server is over.
    Deadline,
}

/// The pings of a connection and the delay that follows them.
pub(super) struct Heartbeat {
    ping: Interval,
    silence: Silence,
}

impl Heartbeat {
    pub(super) fn new(keepalive: Keepalive) -> Self {
        let mut ping = interval_at(Instant::now() + keepalive.interval, keepalive.interval);
        ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self {
            ping,
            silence: Silence::new(keepalive.timeout),
        }
    }

    /// Next thing to do; losing the wait loses nothing.
    pub(super) async fn next(&mut self) -> Beat {
        let Some(deadline) = self.silence.deadline() else {
            self.ping.tick().await;
            return Beat::Ping;
        };
        tokio::select! {
            _ = self.ping.tick() => Beat::Ping,
            () = sleep_until(deadline) => Beat::Deadline,
        }
    }
}

impl Online<'_> {
    pub(super) async fn on_beat(
        &mut self,
        beat: Beat,
        heartbeat: &mut Heartbeat,
    ) -> Result<(), Interruption> {
        match beat {
            Beat::Ping => {
                let received = self.connection.last_received();
                heartbeat.silence.pinged(Moment::now(), received);
                self.connection.ping().await.map_err(|_| Interruption::Lost)
            }
            Beat::Deadline => self.check_silence(&mut heartbeat.silence).await,
        }
    }

    /// End of the delay: what has already arrived is read first, since the
    /// connection may have been busy with something else.
    async fn check_silence(&mut self, silence: &mut Silence) -> Result<(), Interruption> {
        // The runtime looks at the sockets before this goes on.
        tokio::task::yield_now().await;
        match self.connection.next_message().now_or_never() {
            Some(Ok(message)) => return self.on_message(message).await,
            Some(Err(_)) => return Err(Interruption::Lost),
            None => {}
        }
        if silence.is_lost(Moment::now(), self.connection.last_received()) {
            tracing::info!(
                "{} silent: connection judged lost",
                self.link.request.address
            );
            return Err(Interruption::Lost);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
