//! What is told of the queue of a channel: music and videos are mixed in it,
//! and announced apart.

use std::time::Duration;

use disvoice_protocol::{CurrentPlayback, PlaybackMedia, PlaybackQueue};

use super::ChannelQueue;

impl ChannelQueue {
    /// The current entry as it is told at `now`, if it is of this kind.
    pub(in crate::playback) fn told(
        &self,
        media: PlaybackMedia,
        now: Duration,
    ) -> Option<CurrentPlayback> {
        let current = self.current();
        (current.media == media).then(|| CurrentPlayback {
            entry: current.shown.clone(),
            clock: self.current.clock.told(now),
            note: None,
            hold: None,
        })
    }

    /// The entries of this kind that wait, as they are told.
    pub(in crate::playback) fn told_queue(&self, media: PlaybackMedia) -> PlaybackQueue {
        let waiting = self.waiting.iter().filter(|entry| entry.media == media);
        let entries = PlaybackQueue::new(waiting.map(|entry| entry.shown.clone()).collect());
        // Bounded by `add`, and each identifier is given once.
        entries.expect("a queue within its bounds")
    }

    /// How many entries of this kind wait.
    pub(in crate::playback) fn waiting(&self, media: PlaybackMedia) -> usize {
        let waiting = self.waiting.iter();
        waiting.filter(|entry| entry.media == media).count()
    }
}
