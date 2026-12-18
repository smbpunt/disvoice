//! Test idle source: the test sets the reading by hand.

use std::sync::{Arc, Mutex};

use super::{IdleReading, IdleSource};

/// Test source, shared between the engine and the test. Supported, and
/// unavailable until a reading is set.
#[derive(Clone)]
pub(crate) struct FakeIdle {
    reading: Arc<Mutex<IdleReading>>,
    supported: bool,
}

impl Default for FakeIdle {
    fn default() -> Self {
        Self::new(IdleReading::Unavailable)
    }
}

impl FakeIdle {
    /// Supported source that gives `reading` until changed.
    pub(crate) fn new(reading: IdleReading) -> Self {
        Self {
            reading: Arc::new(Mutex::new(reading)),
            supported: true,
        }
    }

    /// Source of a system with no implementation (F292): always
    /// unavailable.
    pub(crate) fn unsupported() -> Self {
        Self {
            supported: false,
            ..Self::default()
        }
    }

    /// Reading given from now on.
    pub(crate) fn set(&self, reading: IdleReading) {
        *self
            .reading
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = reading;
    }
}

impl IdleSource for FakeIdle {
    fn supported(&self) -> bool {
        self.supported
    }

    fn read(&self) -> IdleReading {
        if !self.supported {
            return IdleReading::Unavailable;
        }
        *self
            .reading
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
