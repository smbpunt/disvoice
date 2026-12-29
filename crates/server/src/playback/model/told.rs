//! What is told of a queue.

use std::time::Duration;

use disvoice_protocol::{CurrentPlayback, PlaybackQueue};

use super::Queue;
use crate::playback::entry::Hold;

impl Queue {
    /// The current entry as it is told at `now`.
    pub(in crate::playback) fn told(&self, now: Duration) -> CurrentPlayback {
        CurrentPlayback {
            entry: self.current().shown.clone(),
            clock: self.current.clock.told(now),
            note: self.current().note,
            hold: match self.current.hold {
                Hold::Running | Hold::Paused => None,
                Hold::Held(held) => Some(held.told(now)),
            },
        }
    }

    /// The entries that wait, as they are told.
    pub(in crate::playback) fn told_queue(&self) -> PlaybackQueue {
        self.waiting.told()
    }
}
