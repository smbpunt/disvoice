//! What there is to tell of the queues: what changed, and the messages that
//! say it, each about the music or the videos of one channel.

use std::collections::BTreeSet;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, PlaybackEvent, PlaybackNote, ServerMessage, UserId,
};

use super::Playbacks;
use crate::playback::handle::Deck;
use crate::playback::model::{Outcome, Queue};
use crate::playback::notes::NoteOrigin;

/// Changes not told yet; each is told as it is when it leaves.
#[derive(Debug, Default)]
pub(in crate::playback) struct Untold {
    /// Queues whose current entry changed.
    pub(in crate::playback) current: BTreeSet<Deck>,
    /// Queues whose waiting entries changed.
    pub(in crate::playback) queues: BTreeSet<Deck>,
    /// People to tell the states and the queues of this channel: they just
    /// arrived there, or asked for it.
    pub(in crate::playback) asked: Vec<(UserId, ChannelId)>,
    /// People to tell what plays there, or that nothing does any more, in the
    /// channels they see.
    pub(in crate::playback) all: Vec<(UserId, BTreeSet<Deck>)>,
    /// Entries that just began to play for good (F539).
    pub(in crate::playback) notes: Vec<(NoteOrigin, PlaybackNote)>,
}

impl Untold {
    /// Keeps what this change of a queue is to tell.
    pub(super) fn note(&mut self, deck: Deck, outcome: Outcome) {
        match outcome {
            Outcome::Unchanged => {}
            Outcome::Current => {
                self.current.insert(deck);
            }
            Outcome::Queue => {
                self.queues.insert(deck);
            }
            Outcome::Next | Outcome::Over => {
                self.current.insert(deck);
                self.queues.insert(deck);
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
        let each = self.queues.iter().map(|(deck, queue)| ChannelPlayback {
            channel_id: deck.channel,
            media: deck.media,
            current: queue.told(now),
        });
        each.collect()
    }

    /// `playback_changed`: what plays there at `now`, or that nothing does.
    pub(in crate::playback) fn current_message(&self, deck: Deck, now: Duration) -> ServerMessage {
        ServerMessage::Playback(PlaybackEvent::PlaybackChanged {
            channel_id: deck.channel,
            media: deck.media,
            current: self.queues.get(&deck).map(|queue| queue.told(now)),
        })
    }

    /// This whole queue, in as many `playback_queue_changed` as it takes.
    pub(in crate::playback) fn queue_messages(&self, deck: Deck) -> Vec<ServerMessage> {
        let queue = self.queues.get(&deck).map(Queue::told_queue);
        let told = |change| {
            ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
                channel_id: deck.channel,
                media: deck.media,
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
        let decks = Deck::both(channel);
        let current = decks.map(|deck| self.current_message(deck, now));
        let queues = decks.into_iter().flat_map(|deck| self.queue_messages(deck));
        current.into_iter().chain(queues).collect()
    }
}
