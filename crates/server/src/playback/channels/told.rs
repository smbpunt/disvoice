//! What there is to tell of the queues: what changed, and the messages that
//! say it, each about the music or the videos of one channel.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ChannelPlayback, PlaybackCount, PlaybackEvent, PlaybackQueueChange,
    PlaybackStopReason, ServerMessage, UserId,
};

use super::Playbacks;
use crate::playback::changes::Changes;
use crate::playback::handle::Deck;
use crate::playback::model::{Outcome, Queue};
use crate::playback::notes::NoteOrder;

/// Changes not told yet. What plays is told as it is when it leaves; what
/// waits, by its differences, none left out.
#[derive(Debug, Default)]
pub(in crate::playback) struct Untold {
    /// Queues whose current entry changed.
    pub(in crate::playback) current: BTreeSet<Deck>,
    /// What changed in each queue among the entries that wait.
    pub(in crate::playback) queues: BTreeMap<Deck, Changes>,
    /// Channels whose music was given up, and how many entries went with it
    /// (F549).
    pub(in crate::playback) stopped: Vec<(ChannelId, PlaybackCount)>,
    /// People to tell the states and the queues of this channel: they just
    /// arrived there, or asked for it.
    pub(in crate::playback) asked: Vec<(UserId, ChannelId)>,
    /// People to tell what plays there, or that nothing does any more, in the
    /// channels they see.
    pub(in crate::playback) all: Vec<(UserId, BTreeSet<Deck>)>,
    /// What there is to write in the chat, in this order (F539, F563).
    pub(in crate::playback) notes: Vec<(Deck, NoteOrder)>,
}

impl Untold {
    /// Keeps what this change of a queue is to tell, but for the entries that
    /// wait: `queue`.
    pub(super) fn note(&mut self, deck: Deck, outcome: Outcome) {
        match outcome {
            Outcome::Unchanged | Outcome::Queue => {}
            Outcome::Current | Outcome::Next => {
                self.current.insert(deck);
            }
            Outcome::Over => {
                self.current.insert(deck);
                self.emptied(deck);
            }
        }
    }

    /// Keeps what changed in a queue among the entries that wait.
    pub(super) fn queue(&mut self, deck: Deck, changes: Changes) {
        if !changes.is_empty() {
            self.queues.entry(deck).or_default().extend(changes);
        }
    }

    /// This queue starts, or is over: nothing waits there.
    pub(super) fn emptied(&mut self, deck: Deck) {
        self.queues.entry(deck).or_default().emptied();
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
        change_messages(deck, queue.unwrap_or_default().told_whole())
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

/// `playback_stopped`: the music of this channel was given up.
pub(in crate::playback) fn stopped_message(
    channel_id: ChannelId,
    removed: PlaybackCount,
) -> ServerMessage {
    ServerMessage::Playback(PlaybackEvent::PlaybackStopped {
        channel_id,
        reason: PlaybackStopReason::MusicLost,
        removed,
    })
}

/// `playback_queue_changed` for each of these changes of a queue, in order.
pub(in crate::playback) fn change_messages(
    deck: Deck,
    changes: Vec<PlaybackQueueChange>,
) -> Vec<ServerMessage> {
    let told = |change| {
        ServerMessage::Playback(PlaybackEvent::PlaybackQueueChanged {
            channel_id: deck.channel,
            media: deck.media,
            change,
        })
    };
    changes.into_iter().map(told).collect()
}
