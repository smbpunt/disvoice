//! Clock of the model, behind a trait so tests set the time: the age of a
//! storage preview is read from it (F256), never from the system directly.

use std::fmt::Debug;
use std::time::Instant;

/// Monotonic time read by the model.
pub(crate) trait Clock: Debug + Send + Sync {
    /// Now.
    fn now(&self) -> Instant;
}

/// Clock of the system.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
