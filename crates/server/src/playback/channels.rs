//! What every voice channel plays, and who is seated where, pure logic: each
//! request is checked (`orders`, by `rights::playback`), then acts on one queue
//! (`model`). The music and the videos of a channel are apart (F521): only the
//! seats are common. What there is to tell is gathered in [`Untold`], that the
//! task sends.
//!
//! An entry that is over, or no longer the current one, makes a request
//! succeed without effect: it only came too late.

mod orders;
mod told;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ErrorCode, Nickname, PlaybackCount, PlaybackEntryId, QueuePlace, UserId,
};

pub(super) use told::{Untold, change_messages};

use super::entry::Entry;
use super::handle::{Added, Asker, Deck, Launched, NewEntry};
use super::model::{Outcome, Queue, QueueFull};
use super::notes::NoteOrigin;
use crate::rights::playback::may_control;
use crate::voice::Participant;

/// Why an entry was not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum AddRefusal {
    /// The person is no longer in this voice channel.
    #[error("not in this voice channel")]
    NotInChannel,
    /// F519.
    #[error(transparent)]
    Full(#[from] QueueFull),
}

/// Seat of a person in voice.
#[derive(Debug, Clone, Copy)]
struct Seat {
    channel: ChannelId,
    serial: u64,
}

/// Seats and queues of the voice channels, owned by the task.
#[derive(Debug, Default)]
pub(super) struct Playbacks {
    seats: HashMap<UserId, Seat>,
    queues: BTreeMap<Deck, Queue>,
    /// Entries launched since the start of the server.
    launched: u64,
    untold: Untold,
}

impl Playbacks {
    /// This session is seated in this channel: it learns what plays there
    /// (F543), and the queues left alone go on (F525).
    pub(super) fn seated(&mut self, who: Participant, channel: ChannelId, now: Duration) {
        let Participant { user, serial } = who;
        self.left(user, now);
        self.seats.insert(user, Seat { channel, serial });
        self.change_both(channel, |queue| queue.joined(now));
        self.untold.asked.push((user, channel));
    }

    /// `user` left voice, and what they watched with it.
    pub(super) fn left(&mut self, user: UserId, now: Duration) {
        let Some(Seat { channel, .. }) = self.seats.remove(&user) else {
            return;
        };
        self.change_both(channel, |queue| queue.departed(user, now));
        if self.present(channel).is_empty() {
            self.change_both(channel, |queue| queue.emptied(now));
        }
    }

    /// Those who are in this channel.
    pub(super) fn present(&self, channel: ChannelId) -> Vec<UserId> {
        let seats = self.seats.iter();
        let there = seats.filter(|(_, seat)| seat.channel == channel);
        there.map(|(user, _)| *user).collect()
    }

    /// Adds these entries, at least one, until the first that the queue does
    /// not take (F519); refused if it is the very first.
    pub(super) fn add_all(
        &mut self,
        entries: Vec<NewEntry>,
        now: Duration,
    ) -> Result<Added, AddRefusal> {
        let mut places = Vec::with_capacity(entries.len());
        for entry in entries {
            match self.add(entry, now) {
                Ok(place) => places.push(place),
                Err(refusal) if places.is_empty() => return Err(refusal),
                Err(_) => break,
            }
        }
        let position = *places.first().ok_or(QueueFull)?;
        let count = PlaybackCount::new(places.len() as u64).map_err(|_| QueueFull)?;
        Ok(Added { position, count })
    }

    /// Adds an entry already resolved, whose right was checked, at the end of
    /// its queue; its place there.
    pub(super) fn add(&mut self, new: NewEntry, now: Duration) -> Result<QueuePlace, AddRefusal> {
        let deck = new.deck;
        if !self.is_in(new.requester.user_id, deck.channel) {
            return Err(AddRefusal::NotInChannel);
        }
        let id = PlaybackEntryId::new(self.launched + 1).map_err(|_| QueueFull)?;
        let entry = Entry {
            origin: Some(NoteOrigin::new(new.requester.user_id, new.text_channel)),
            shown: new.shown(id),
        };
        let place = match self.queues.get_mut(&deck) {
            Some(queue) => {
                let place = queue.add(entry)?;
                self.untold.queue(deck, queue.take_changes());
                place
            }
            None => {
                let first = QueuePlace::new(0).map_err(|_| QueueFull)?;
                let queue = Queue::starting(deck.media, entry, now);
                self.queues.insert(deck, queue);
                self.untold.emptied(deck);
                self.change(deck, |_| Outcome::Next);
                first
            }
        };
        self.launched += 1;
        Ok(place)
    }

    /// Where this entry is the current one, for someone seated in its channel;
    /// `None` if the entry is over or waits, `invalid_state` for
    /// someone who is not in its channel.
    fn current_deck(
        &self,
        asker: Asker,
        entry_id: PlaybackEntryId,
    ) -> Result<Option<Deck>, ErrorCode> {
        let Some((deck, _)) = self.find(entry_id) else {
            return Ok(None);
        };
        if !self.sits(asker, deck.channel) {
            return Err(ErrorCode::InvalidState);
        }
        let queue = self.queues.get(&deck);
        let current = queue.is_some_and(|queue| queue.is_current(entry_id));
        Ok(current.then_some(deck))
    }

    /// Place and requester of an entry that plays or waits.
    fn find(&self, entry_id: PlaybackEntryId) -> Option<(Deck, UserId)> {
        let found = |launched: &Launched| launched.entry_id == entry_id;
        let launched = self.launched().find(found)?;
        Some((launched.deck, launched.requester))
    }

    /// Every entry that plays or waits, in every channel.
    pub(super) fn launched(&self) -> impl Iterator<Item = Launched> {
        self.queues.iter().flat_map(|(deck, queue)| {
            queue.entries().map(|entry| Launched {
                entry_id: entry.shown.entry_id,
                deck: *deck,
                requester: entry.shown.requester.user_id,
            })
        })
    }

    fn check_control(
        &self,
        asker: Asker,
        channel: ChannelId,
        requester: UserId,
    ) -> Result<(), ErrorCode> {
        let caller = asker.who.user;
        let seated = |user| {
            if user == caller {
                self.sits(asker, channel)
            } else {
                self.is_in(user, channel)
            }
        };
        if may_control(asker.role, caller, requester, seated) {
            Ok(())
        } else {
            Err(ErrorCode::Forbidden)
        }
    }

    /// Is `user` in this channel?
    fn is_in(&self, user: UserId, channel: ChannelId) -> bool {
        let seat = self.seats.get(&user);
        seat.is_some_and(|seat| seat.channel == channel)
    }

    /// Is this very session in this channel? One that was replaced no longer
    /// acts from there.
    fn sits(&self, asker: Asker, channel: ChannelId) -> bool {
        let seat = self.seats.get(&asker.who.user);
        seat.is_some_and(|seat| seat.channel == channel && seat.serial == asker.who.serial)
    }

    /// Removes these entries, the current ones included: they are no longer
    /// allowed (F541), or their channel is gone (F525).
    pub(super) fn remove(&mut self, gone: &HashSet<PlaybackEntryId>, now: Duration) {
        for deck in self.decks() {
            self.change(deck, |queue| {
                queue.remove(|entry| gone.contains(&entry.shown.entry_id), now)
            });
        }
    }

    /// `user` is to be told everything that plays, and the end of what is
    /// `held` but plays no more.
    pub(super) fn tell_all(&mut self, user: UserId, held: Vec<Deck>) {
        let playing = self.decks().into_iter();
        self.untold.all.push((user, playing.chain(held).collect()));
    }

    /// Where something plays.
    fn decks(&self) -> Vec<Deck> {
        self.queues.keys().copied().collect()
    }

    /// `user` has a new nickname.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        for queue in self.queues.values_mut() {
            queue.rename(user, nickname);
        }
    }

    /// When something happens by itself, in any channel.
    pub(super) fn deadline(&self) -> Option<Duration> {
        self.queues.values().filter_map(Queue::deadline).min()
    }

    /// Everything that had to happen by itself until `now`, each at its own
    /// time: a late wake-up shifts nothing.
    pub(super) fn expire(&mut self, now: Duration) {
        for deck in self.decks() {
            while let Some(at) = self.due(deck, now) {
                self.change(deck, |queue| queue.expire(at));
            }
        }
    }

    fn due(&self, deck: Deck, now: Duration) -> Option<Duration> {
        let deadline = self.queues.get(&deck)?.deadline()?;
        (deadline <= now).then_some(deadline)
    }

    /// What happens to the channel itself happens to both its queues.
    fn change_both(&mut self, channel: ChannelId, change: impl Fn(&mut Queue) -> Outcome) {
        for deck in Deck::both(channel) {
            self.change(deck, &change);
        }
    }

    /// Changes this queue, if something plays there, and keeps what there is
    /// to tell.
    fn change(&mut self, deck: Deck, change: impl FnOnce(&mut Queue) -> Outcome) {
        // Without a refusal to give, there is nothing to return.
        let _ = self.try_change(deck, |queue| Ok(change(queue)));
    }

    fn try_change(
        &mut self,
        deck: Deck,
        change: impl FnOnce(&mut Queue) -> Result<Outcome, ErrorCode>,
    ) -> Result<(), ErrorCode> {
        let Some(queue) = self.queues.get_mut(&deck) else {
            return Ok(());
        };
        let outcome = change(queue)?;
        self.untold.notes.extend(queue.take_note());
        self.untold.queue(deck, queue.take_changes());
        self.untold.note(deck, outcome);
        if outcome == Outcome::Over {
            self.queues.remove(&deck);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
