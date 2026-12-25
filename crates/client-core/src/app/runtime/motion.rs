//! Reading of the system's request for fewer animations (F497), before the
//! first screen then at each return of the window to the foreground, outside
//! the Tokio tasks (a system call). Changing the setting takes the user out of
//! Disvoice: no observer is needed. Thin layer around a [`MotionSetting`].

use std::sync::Arc;

use tokio::task::{JoinError, JoinHandle};

use crate::desktop::{MotionPreference, MotionSetting};

/// One reading at launch, then one per return to the foreground.
pub(super) struct MotionDriver {
    source: Option<Arc<dyn MotionSetting>>,
    /// Reading in progress, kept across the wake-ups of the engine.
    reading: Option<JoinHandle<MotionPreference>>,
    foreground: bool,
}

impl MotionDriver {
    /// Without a system, nothing is ever read.
    pub(super) fn new(source: Option<Arc<dyn MotionSetting>>) -> Self {
        Self {
            source,
            reading: None,
            foreground: false,
        }
    }

    /// The setting at launch, before the first screen.
    pub(super) async fn first(&self) -> MotionPreference {
        match &self.source {
            Some(source) => finished(read(source).await).unwrap_or_default(),
            None => MotionPreference::default(),
        }
    }

    /// The window is in the foreground or not: on its return, a reading
    /// starts. One still in progress is dropped, the setting may have changed
    /// since.
    pub(super) fn follow(&mut self, foreground: bool) {
        let back = foreground && !self.foreground;
        self.foreground = foreground;
        if let Some(source) = self.source.as_ref().filter(|_| back) {
            self.reading = Some(read(source));
        }
    }

    /// Whether a reading is in progress.
    pub(super) fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// The setting read; `None` when the reading failed, the last one stands.
    /// Cancel safe.
    pub(super) async fn next(&mut self) -> Option<MotionPreference> {
        let Some(reading) = &mut self.reading else {
            return std::future::pending().await;
        };
        let result = reading.await;
        self.reading = None;
        finished(result)
    }
}

fn read(source: &Arc<dyn MotionSetting>) -> JoinHandle<MotionPreference> {
    let source = Arc::clone(source);
    tokio::task::spawn_blocking(move || source.read())
}

/// What a reading gave; one that panicked is logged.
fn finished(result: Result<MotionPreference, JoinError>) -> Option<MotionPreference> {
    result
        .inspect_err(|error| tracing::warn!("animation setting not read: {error}"))
        .ok()
}
