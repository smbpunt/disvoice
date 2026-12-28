//! What there is to tell of the queues: what changed, and the messages that
//! say it. Music and videos are told apart: each message is about one kind.

use std::collections::BTreeSet;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, PlaybackEvent, PlaybackMedia, PlaybackNote, ServerMessage, UserId,
};

use super::{ChannelQueue, Playbacks};
use crate::playback::model::Outcome;
use crate::playback::notes::NoteOrigin;

/// One of the two queues of a channel.
pub(in crate::playback) type Told = (ChannelId, PlaybackMedia);

/// Changes not told yet; each is told as it is when it leaves.
#[derive(Debug, Default)]
pub(in crate::playback) struct Untold {
    /// Queues whose current entry changed.
    pub(in crate::playback) current: BTreeSet<Told>,
    /// Queues whose waiting entries changed.
    pub(in crate::playback) queues: BTreeSet<Told>,
    /// People to tell the state and the queues of this channel: they just
    /// arrived there, or asked for it.
    pub(in crate::playback) asked: Vec<(UserId, ChannelId)>,
    /// People to tell what plays in each of these channels, if they see it.
    pub(in crate::playback) all: Vec<(UserId, BTreeSet<ChannelId>)>,
    /// Entries that just began to play for good (F539).
    pub(in crate::playback) notes: Vec<(NoteOrigin, PlaybackNote)>,
}

/// What tells the kinds that a change touched.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seen {
    current: PlaybackMedia,
    waiting: [usize; PlaybackMedia::ALL.len()],
}

impl Seen {
    pub(super) fn of(queue: &ChannelQueue) -> Self {
        Self {
            current: queue.current().media,
            waiting: PlaybackMedia::ALL.map(|media| queue.waiting(media)),
        }
    }
}

impl Untold {
    /// Keeps what this change is to tell: what is neither the kind of the
    /// current entry, before or after, nor that of an entry that waits no
    /// more, did not change.
    pub(super) fn note(
        &mut self,
        (channel, outcome): (ChannelId, Outcome),
        before: Seen,
        after: Seen,
    ) {
        match outcome {
            Outcome::Unchanged => return,
            Outcome::Current => {
                self.current.insert((channel, after.current));
            }
            Outcome::Queue => {}
            Outcome::Next | Outcome::Over => {
                for media in [before.current, after.current] {
                    self.current.insert((channel, media));
                    self.queues.insert((channel, media));
                }
            }
        }
        for (rank, media) in PlaybackMedia::ALL.into_iter().enumerate() {
            // Dropped with what still waited there.
            let left = match outcome {
                Outcome::Over => 0,
                Outcome::Unchanged | Outcome::Current | Outcome::Queue | Outcome::Next => {
                    after.waiting[rank]
                }
            };
            if before.waiting[rank] != left {
                self.queues.insert((channel, media));
            }
        }
    }
}

impl Playbacks {
    /// What there is to tell since the last call.
    pub(in crate::playback) fn take_untold(&mut self) -> Untold {
        std::mem::take(&mut self.untold)
    }

    /// Everything that plays, as it is told at `now`.
    pub(in crate::playback) fn playing(&self, now: Duration) -> Vec<ChannelPlayback> {
        let each = self.queues.iter().flat_map(|(channel_id, queue)| {
            PlaybackMedia::ALL.into_iter().filter_map(move |media| {
                Some(ChannelPlayback {
                    channel_id: *channel_id,
                    media,
                    current: queue.told(media, now)?,
                })
            })
        });
        each.collect()
    }

    /// `playback_changed` of these queues at `now`, each with its channel:
    /// what plays, then what plays no more. A channel that goes from a music
    /// to a video is never said to play nothing, on which a client would put
    /// the video away.
    pub(in crate::playback) fn current_messages(
        &self,
        queues: impl IntoIterator<Item = Told>,
        now: Duration,
    ) -> Vec<(ChannelId, ServerMessage)> {
        let (mut plays, mut over) = (Vec::new(), Vec::new());
        for (channel_id, media) in queues {
            let queue = self.queues.get(&channel_id);
            let current = queue.and_then(|queue| queue.told(media, now));
            let messages = match current {
                Some(_) => &mut plays,
                None => &mut over,
            };
            let message = ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
                channel_id,
                media,
                current,
            });
            messages.push((channel_id, message));
        }
        plays.append(&mut over);
        plays
    }

    /// The same for both kinds of a channel.
    pub(in crate::playback) fn current_of(
        &self,
        channel: ChannelId,
        now: Duration,
    ) -> Vec<ServerMessage> {
        let both = PlaybackMedia::ALL.map(|media| (channel, media));
        let messages = self.current_messages(both, now).into_iter();
        messages.map(|(_, message)| message).collect()
    }

    /// The whole queue of this kind in this channel, in as many
    /// `playback_queue_changed` as it takes.
    pub(in crate::playback) fn queue_messages(
        &self,
        (channel_id, media): Told,
    ) -> Vec<ServerMessage> {
        let queue = self.queues.get(&channel_id);
        let queue = queue.map(|queue| queue.told_queue(media));
        let told = |change| {
            ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                channel_id,
                media,
                change,
            })
        };
        let changes = queue.unwrap_or_default().told_whole();
        changes.into_iter().map(told).collect()
    }

    /// Everything about this channel at `now`, for whoever is in it.
    pub(in crate::playback) fn whole(
        &self,
        channel: ChannelId,
        now: Duration,
    ) -> Vec<ServerMessage> {
        let queues = PlaybackMedia::ALL.map(|media| self.queue_messages((channel, media)));
        let mut messages = self.current_of(channel, now);
        messages.extend(queues.into_iter().flatten());
        messages
    }
}
