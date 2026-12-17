//! Clock of the model, behind a trait so tests set the time: the age of a
//! storage preview is read from it (F256), and the date a storage alert
//! banner was closed (F267), never from the system directly.

use std::fmt::Debug;
use std::time::Instant;

use disvoice_protocol::Timestamp;

/// Time read by the model.
pub(crate) trait Clock: Debug + Send + Sync {
    /// Now, on the monotonic clock: ages within a session.
    fn now(&self) -> Instant;

    /// Now, as a UTC date: what is kept from one launch to the next.
    fn date(&self) -> Timestamp;
}

/// Clock of the system.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn date(&self) -> Timestamp {
        Timestamp(chrono::Utc::now().timestamp_millis())
    }
}
