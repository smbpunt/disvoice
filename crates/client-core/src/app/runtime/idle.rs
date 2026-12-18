//! Reading of the system idle time for the automatic "Away" (F288, F289):
//! every [`IDLE_PERIOD`] in the client, only while the model wants it,
//! outside the Tokio tasks (the call has no guaranteed delay). Thin layer
//! around an [`IdleSource`].

use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio::time::Interval;

use super::ticker;
use crate::presence::{IdleReading, IdleSource};

/// Time between two readings in the client (T99: a reading costs
/// microseconds).
pub const IDLE_PERIOD: Duration = Duration::from_secs(5);

/// Periodic reading of the source.
pub(super) struct IdleDriver {
    source: Arc<dyn IdleSource>,
    ticker: Interval,
    /// Reading in progress, kept across the wake-ups of the engine.
    reading: Option<JoinHandle<IdleReading>>,
    /// The model wants readings.
    on: bool,
}

impl IdleDriver {
    /// Reads `source` every `period`.
    pub(super) fn new(source: Box<dyn IdleSource>, period: Duration) -> Self {
        Self {
            source: Arc::from(source),
            ticker: ticker(period),
            reading: None,
            on: false,
        }
    }

    /// Whether this system has an idle source at all (F292).
    pub(super) fn supported(&self) -> bool {
        self.source.supported()
    }

    /// Reads from now on, or stops. Stopped, a reading in progress is
    /// dropped and the next start reads at once.
    pub(super) fn follow(&mut self, wanted: bool) {
        if !wanted && self.on {
            self.reading = None;
            self.ticker.reset_immediately();
        }
        self.on = wanted;
    }

    /// Whether readings are wanted.
    pub(super) fn is_on(&self) -> bool {
        self.on
    }

    /// Next reading, at the next tick. Cancel safe: a reading started
    /// before the engine woke up for something else is kept.
    pub(super) async fn next(&mut self) -> IdleReading {
        let reading = match &mut self.reading {
            Some(reading) => reading,
            None => {
                self.ticker.tick().await;
                let source = Arc::clone(&self.source);
                self.reading
                    .insert(tokio::task::spawn_blocking(move || source.read()))
            }
        };
        let result = reading.await;
        self.reading = None;
        result.unwrap_or(IdleReading::Unavailable)
    }
}
