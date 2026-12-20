//! Reading of the system's "Do not disturb" mode (F344): every
//! [`QUIET_PERIOD`], only while the model wants it, outside the Tokio
//! tasks (a system call). The model keeps the last reading, so that the
//! decision for a message sound never waits on the system. Thin layer
//! around a [`QuietHours`].

use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinHandle;
use tokio::time::Interval;

use super::ticker;
use crate::desktop::{QuietHours, QuietMode};

/// Time between two readings: the mode switched on, a message sound may
/// still play for this long. A reading costs microseconds.
const QUIET_PERIOD: Duration = Duration::from_secs(2);

/// Periodic reading of the mode, where the system can tell it.
pub(super) struct QuietDriver {
    source: Option<Arc<dyn QuietHours>>,
    ticker: Interval,
    /// Reading in progress, kept across the wake-ups of the engine.
    reading: Option<JoinHandle<QuietMode>>,
    /// The model wants readings.
    on: bool,
}

impl QuietDriver {
    /// Reads `source`, if the system can tell its mode.
    pub(super) fn new(source: Option<Arc<dyn QuietHours>>) -> Self {
        Self {
            source: source.filter(|source| source.available()),
            ticker: ticker(QUIET_PERIOD),
            reading: None,
            on: false,
        }
    }

    /// Whether the client can read the mode on this system (F349).
    pub(super) fn available(&self) -> bool {
        self.source.is_some()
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

    /// Whether readings are wanted and possible.
    pub(super) fn is_on(&self) -> bool {
        self.on && self.source.is_some()
    }

    /// Next reading, at the next tick; a reading that failed is
    /// "inactive". Cancel safe: a reading started before the engine woke
    /// up for something else is kept.
    pub(super) async fn next(&mut self) -> QuietMode {
        let Some(source) = &self.source else {
            return std::future::pending().await;
        };
        let reading = match &mut self.reading {
            Some(reading) => reading,
            None => {
                self.ticker.tick().await;
                let source = Arc::clone(source);
                self.reading
                    .insert(tokio::task::spawn_blocking(move || source.read()))
            }
        };
        let result = reading.await;
        self.reading = None;
        result.unwrap_or_default()
    }
}
