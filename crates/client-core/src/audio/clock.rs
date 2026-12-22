//! Clock of the processing thread (frame arrival, jitter buffer),
//! replaceable in tests.

use std::time::{Duration, Instant};

/// Source of elapsed time, shared by the processing thread and the
/// microphone callback, which dates what it captures: reading it neither
/// allocates nor blocks.
pub(crate) trait Clock: Send + Sync {
    /// Time elapsed since a fixed origin.
    fn now(&self) -> Duration;
}

/// Monotonic system clock.
pub(crate) struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// Test clock, advanced by hand.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct ManualClock {
    nanos: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(test)]
impl ManualClock {
    pub(crate) fn advance(&self, duration: Duration) {
        let nanos = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        self.nanos
            .fetch_add(nanos, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
impl Clock for ManualClock {
    fn now(&self) -> Duration {
        Duration::from_nanos(self.nanos.load(std::sync::atomic::Ordering::Relaxed))
    }
}
