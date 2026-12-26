//! Wall clock, and the time that paces what plays: behind traits so they can
//! be driven in tests.

use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use disvoice_protocol::Timestamp;
use tokio::sync::watch;

/// Source of the current time.
pub trait Clock: Send + Sync {
    /// Current instant.
    fn now(&self) -> Timestamp;
}

/// System clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        Timestamp(millis)
    }
}

/// Manual clock for tests: it only advances on request.
#[derive(Debug)]
pub struct ManualClock {
    millis: AtomicI64,
}

impl ManualClock {
    /// Clock stopped at `start`.
    pub fn new(start: Timestamp) -> Self {
        Self {
            millis: AtomicI64::new(start.0),
        }
    }

    /// Advances the clock by `seconds` seconds.
    pub fn advance_seconds(&self, seconds: i64) {
        self.millis.fetch_add(seconds * 1000, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.millis.load(Ordering::SeqCst))
    }
}

/// Time that only goes forward, for the music and the videos: the wall clock
/// can be set back or jump while something plays.
pub trait Timer: Send + Sync {
    /// Time elapsed since an origin of its own.
    fn elapsed(&self) -> Duration;
    /// Waits until [`Timer::elapsed`] reaches `at`.
    fn reach(&self, at: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

/// Monotonic time of the system.
#[derive(Debug, Clone, Copy)]
pub struct SystemTimer {
    origin: Instant,
}

impl Default for SystemTimer {
    fn default() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Timer for SystemTimer {
    fn elapsed(&self) -> Duration {
        self.origin.elapsed()
    }

    fn reach(&self, at: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        // Within the reach of an `Instant`: a few hours from now at most.
        Box::pin(tokio::time::sleep_until((self.origin + at).into()))
    }
}

/// Manual time for tests: it only advances on request, and wakes up those
/// who wait for it.
#[derive(Debug, Default)]
pub struct ManualTimer {
    elapsed: watch::Sender<Duration>,
}

impl ManualTimer {
    /// Advances the time.
    pub fn advance(&self, by: Duration) {
        self.elapsed.send_modify(|elapsed| *elapsed += by);
    }
}

impl Timer for ManualTimer {
    fn elapsed(&self) -> Duration {
        *self.elapsed.borrow()
    }

    fn reach(&self, at: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        let mut elapsed = self.elapsed.subscribe();
        Box::pin(async move {
            // The sender is `self`, borrowed: it cannot be gone.
            let _ = elapsed.wait_for(|elapsed| *elapsed >= at).await;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_advances_on_demand() {
        let clock = ManualClock::new(Timestamp(1_000));
        assert_eq!(clock.now(), Timestamp(1_000));
        clock.advance_seconds(2);
        assert_eq!(clock.now(), Timestamp(3_000));
    }

    #[test]
    fn system_clock_is_after_2025() {
        assert!(SystemClock.now() > Timestamp(1_735_689_600_000));
    }

    #[tokio::test]
    async fn a_manual_timer_wakes_up_once_reached() {
        let timer = ManualTimer::default();
        let second = Duration::from_secs(1);
        let mut waiting = timer.reach(second * 2);
        timer.advance(second);
        let early = tokio::time::timeout(Duration::ZERO, &mut waiting).await;
        assert!(early.is_err());
        timer.advance(second);
        waiting.await;
        assert_eq!(timer.elapsed(), second * 2);
    }

    #[tokio::test]
    async fn the_system_timer_only_goes_forward() {
        let timer = SystemTimer::default();
        let at = timer.elapsed() + Duration::from_millis(5);
        timer.reach(at).await;
        assert!(timer.elapsed() >= at);
    }
}
