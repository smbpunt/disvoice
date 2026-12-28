//! The clock of the tests: that of the runtime, which they can move while no
//! process runs. The time of the day follows it.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use disvoice_music::ytdlp::WallClock;
use tokio::time::Instant;

#[derive(Clone)]
pub struct Clock {
    day: SystemTime,
    from: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            day: SystemTime::now(),
            from: Instant::now(),
        }
    }
}

impl Clock {
    pub fn shared(&self) -> Arc<dyn WallClock> {
        Arc::new(self.clone())
    }
}

impl WallClock for Clock {
    fn now(&self) -> SystemTime {
        self.day + self.from.elapsed()
    }
}

/// Moves the clock.
pub async fn later(time: Duration) {
    tokio::time::pause();
    tokio::time::advance(time).await;
    tokio::time::resume();
}
