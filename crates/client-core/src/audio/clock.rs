//! Horloge du thread de traitement (arrivée des trames, tampon de gigue),
//! remplaçable en test.

use std::time::{Duration, Instant};

/// Source du temps écoulé.
pub(crate) trait Clock: Send {
    /// Temps écoulé depuis une origine fixe.
    fn now(&self) -> Duration;
}

/// Horloge monotone du système.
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

/// Horloge de test, avancée à la main.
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
