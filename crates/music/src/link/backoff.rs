//! How long to wait before the next connection. Pure.

use std::time::Duration;

/// Delays of the connection.
#[derive(Debug, Clone, Copy)]
pub struct Delays {
    /// First wait after a lost connection; doubled each time.
    pub lost: Duration,
    /// Longest one: short, the music resumes only if the program is back
    /// within a minute (F549).
    pub lost_most: Duration,
    /// First wait after a refusal; doubled each time.
    pub refused: Duration,
    /// Longest one.
    pub refused_most: Duration,
    /// A connection that lasted this long starts the waits afresh.
    pub settled: Duration,
    /// Time between two signs of life asked of the server.
    pub ping: Duration,
    /// Silence of the server after which the connection counts as lost.
    pub silence: Duration,
}

impl Default for Delays {
    fn default() -> Self {
        Self {
            lost: Duration::from_secs(1),
            lost_most: Duration::from_secs(15),
            refused: Duration::from_secs(30),
            refused_most: Duration::from_secs(300),
            settled: Duration::from_secs(30),
            ping: Duration::from_secs(10),
            silence: Duration::from_secs(30),
        }
    }
}

/// Failures in a row, of each kind.
#[derive(Debug, Default)]
pub(super) struct Backoff {
    lost: u32,
    refused: u32,
}

impl Backoff {
    /// The connection lasted `lasted` once accepted.
    pub(super) fn connected(&mut self, lasted: Duration, delays: &Delays) {
        if lasted >= delays.settled {
            *self = Self::default();
        }
    }

    /// Wait after a connection lost or impossible.
    pub(super) fn after_loss(&mut self, delays: &Delays) -> Duration {
        doubled(delays.lost, &mut self.lost, delays.lost_most)
    }

    /// Wait after a refusal of the server.
    pub(super) fn after_refusal(&mut self, delays: &Delays) -> Duration {
        doubled(delays.refused, &mut self.refused, delays.refused_most)
    }
}

fn doubled(first: Duration, failures: &mut u32, most: Duration) -> Duration {
    let wait = first.saturating_mul(2_u32.saturating_pow(*failures));
    *failures = failures.saturating_add(1);
    wait.min(most)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(mut wait: impl FnMut() -> Duration, times: usize) -> Vec<u64> {
        (0..times).map(|_| wait().as_secs()).collect()
    }

    #[test]
    fn waits_grow_to_their_bound() {
        let delays = Delays::default();
        let mut backoff = Backoff::default();
        let lost = seconds(|| backoff.after_loss(&delays), 6);
        assert_eq!(lost, [1, 2, 4, 8, 15, 15]);
        let refused = seconds(|| backoff.after_refusal(&delays), 6);
        assert_eq!(refused, [30, 60, 120, 240, 300, 300]);
        let forever = seconds(|| backoff.after_loss(&delays), 100);
        assert_eq!(forever.last(), Some(&15));
    }

    /// A server that accepts then drops the program at once is not hammered.
    #[test]
    fn only_a_lasting_connection_starts_afresh() {
        let delays = Delays::default();
        let mut backoff = Backoff::default();
        seconds(|| backoff.after_loss(&delays), 3);
        backoff.connected(Duration::from_secs(1), &delays);
        assert_eq!(backoff.after_loss(&delays).as_secs(), 8);
        backoff.connected(Duration::from_secs(30), &delays);
        assert_eq!(backoff.after_loss(&delays).as_secs(), 1);
    }
}
