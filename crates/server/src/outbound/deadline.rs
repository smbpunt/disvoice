//! The single deadline of a load (F408): resolution, connection, TLS,
//! request, headers, body and redirects share it.

use std::future::Future;
use std::time::Duration;

use tokio::time::Instant;

use super::error::OutboundError;

/// Longest load, everything included.
pub const LOAD_TIME: Duration = Duration::from_secs(10);

/// End of a load. Runs on the Tokio clock, paused in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadline(Instant);

impl Deadline {
    /// A deadline [`LOAD_TIME`] from now: the start of a load.
    pub fn start() -> Self {
        Self(Instant::now() + LOAD_TIME)
    }

    /// Runs `step` until the deadline; past it, the step is dropped (its
    /// connection closed) and the load fails, even if the step was ready.
    pub(crate) async fn run<T>(
        self,
        step: impl Future<Output = Result<T, OutboundError>>,
    ) -> Result<T, OutboundError> {
        let result = tokio::time::timeout_at(self.0, step)
            .await
            .unwrap_or(Err(OutboundError::Deadline));
        if Instant::now() >= self.0 {
            return Err(OutboundError::Deadline);
        }
        result
    }
}
