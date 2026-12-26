//! What there is to tell of the queues: what changed, and the messages that
//! say it.

use std::collections::BTreeSet;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ChannelPlayback, PlaybackEvent, PlaybackNote, UserId};

use super::{ChannelQueue, Playbacks};
use crate::playback::notes::NoteOrigin;

/// Changes not told yet; each is told as it is when it leaves.
#[derive(Debug, Default)]
pub(in crate::playback) struct Untold {
    /// Channels whose current entry changed.
    pub(in crate::playback) current: BTreeSet<ChannelId>,
    /// Channels whose volume or waiting entries changed.
    pub(in crate::playback) queues: BTreeSet<ChannelId>,
    /// People to tell the state and the queue of this channel: they just
    /// arrived there, or asked for it.
    pub(in crate::playback) asked: Vec<(UserId, ChannelId)>,
    /// People to tell what plays in each of these channels, if they see it.
    pub(in crate::playback) all: Vec<(UserId, BTreeSet<ChannelId>)>,
    /// Entries that just began to play for good (F539).
    pub(in crate::playback) notes: Vec<(NoteOrigin, PlaybackNote)>,
}

impl Playbacks {
    /// What there is to tell since the last call.
    pub(in crate::playback) fn take_untold(&mut self) -> Untold {
        std::mem::take(&mut self.untold)
    }

    /// Every channel that plays, as it is told at `now`.
    pub(in crate::playback) fn playing(&self, now: Duration) -> Vec<ChannelPlayback> {
        let playing = self.queues.iter().map(|(channel, queue)| ChannelPlayback {
            channel_id: *channel,
            current: queue.told(now),
        });
        playing.collect()
    }

    /// `playback_changed` of this channel at `now`.
    pub(in crate::playback) fn current_event(
        &self,
        channel_id: ChannelId,
        now: Duration,
    ) -> PlaybackEvent {
        let queue = self.queues.get(&channel_id);
        PlaybackEvent::PlaybackChanged {
            channel_id,
            current: queue.map(|queue| queue.told(now)),
        }
    }

    /// `playback_queue_changed` of this channel.
    pub(in crate::playback) fn queue_event(&self, channel_id: ChannelId) -> PlaybackEvent {
        let queue = self.queues.get(&channel_id);
        let (volume, entries) = queue.map(ChannelQueue::told_queue).unwrap_or_default();
        PlaybackEvent::PlaybackQueueChanged {
            channel_id,
            volume,
            entries,
        }
    }
}
