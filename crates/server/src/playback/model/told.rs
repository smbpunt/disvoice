//! What is told of a queue.

use std::time::Duration;

use disvoice_protocol::{CurrentPlayback, PlaybackQueue};

use super::Queue;

impl Queue {
    /// The current entry as it is told at `now`.
    pub(in crate::playback) fn told(&self, now: Duration) -> CurrentPlayback {
        CurrentPlayback {
            entry: self.current().shown.clone(),
            clock: self.current.clock.told(now),
            note: None,
            hold: None,
        }
    }

    /// The entries that wait, as they are told.
    pub(in crate::playback) fn told_queue(&self) -> PlaybackQueue {
        let waiting = self.waiting.iter().map(|entry| entry.shown.clone());
        // Bounded by `add`, and each identifier is given once.
        PlaybackQueue::new(waiting.collect()).expect("a queue within its bounds")
    }
}
