//! What every voice channel plays, and who is seated where, pure logic: each
//! request is checked (`orders`, by `rights::playback`), then acts on one queue
//! (`model`); what is launched enters by `additions`. The music and the videos
//! of a channel are apart (F521): only the seats are common. What there is to
//! tell is gathered in [`Untold`], that the task sends; what the voice task is
//! to play follows from the queues (`sound`). What the music program gives is
//! common to them all (`supply`).
//!
//! An entry that is over, or no longer the current one, makes a request
//! succeed without effect: it only came too late.

mod additions;
mod orders;
mod rights;
mod sound;
mod supply;
mod told;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ErrorCode, MessageId, Nickname, PlaybackEntryId, UserId};

pub(super) use told::{Untold, change_messages, stopped_message};

use super::handle::{Asker, Deck, Launched};
use super::model::{Outcome, Queue, QueueFull};
use crate::music::sound::Supply;
use crate::rights::RightsTable;
use crate::rights::playback::LaunchLost;
use crate::voice::{Cue, Participant};

/// Why an entry was not added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum AddRefusal {
    /// The person is no longer in this voice channel.
    #[error("not in this voice channel")]
    NotInChannel,
    /// They may not launch there (F541, F542), or it is gone.
    #[error(transparent)]
    NotAllowed(#[from] LaunchLost),
    /// F519.
    #[error(transparent)]
    Full(#[from] QueueFull),
}

/// Seat of a person in voice.
#[derive(Debug, Clone, Copy)]
struct Seat {
    channel: ChannelId,
    serial: u64,
    /// Moved there without seeing the channel (F110).
    guest: bool,
}

/// Seats and queues of the voice channels, owned by the task.
#[derive(Debug, Default)]
pub(super) struct Playbacks {
    /// The last rights received; nobody has any before the first.
    rights: Arc<RightsTable>,
    seats: HashMap<UserId, Seat>,
    queues: BTreeMap<Deck, Queue>,
    /// Entries launched since the start of the server.
    launched: u64,
    untold: Untold,
    /// What the voice task was last ordered to play in each channel.
    cues: BTreeMap<ChannelId, Cue>,
    /// What the music program gives.
    supply: Supply,
}

impl Playbacks {
    /// This session is seated in this channel, as its guest or not (F110): it
    /// learns what plays there (F543), and the queues left alone go on (F525).
    pub(super) fn seated(
        &mut self,
        who: Participant,
        (channel, guest): (ChannelId, bool),
        now: Duration,
    ) {
        let Participant { user, serial } = who;
        self.left(user, now);
        let seat = Seat {
            channel,
            serial,
            guest,
        };
        self.seats.insert(user, seat);
        self.change_both(channel, |queue| queue.joined(now));
        self.untold.asked.push((user, channel));
    }

    /// `user` left voice, and what they watched with it. A guest no longer
    /// reaches the channel: what they launched there goes too (X200).
    pub(super) fn left(&mut self, user: UserId, now: Duration) {
        let Some(Seat { channel, guest, .. }) = self.seats.remove(&user) else {
            return;
        };
        self.change_both(channel, |queue| queue.departed(user, now));
        if self.present(channel).is_empty() {
            self.change_both(channel, |queue| queue.emptied(now));
        }
        if guest {
            self.remove_unallowed(now);
        }
    }

    /// Those who are in this channel.
    pub(super) fn present(&self, channel: ChannelId) -> Vec<UserId> {
        let seats = self.seats.iter();
        let there = seats.filter(|(_, seat)| seat.channel == channel);
        there.map(|(user, _)| *user).collect()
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
    fn launched(&self) -> impl Iterator<Item = Launched> {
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
        if self
            .rights
            .may_control(channel, asker.powers, (caller, requester), seated)
        {
            Ok(())
        } else {
            Err(ErrorCode::Forbidden)
        }
    }

    /// Seat of `user` in this channel. One that the rights no longer leave them
    /// counts for nothing, even before the voice says that they left (F607).
    fn seat_in(&self, user: UserId, channel: ChannelId) -> Option<Seat> {
        let seat = self.seats.get(&user).copied();
        let seat = seat.filter(|seat| seat.channel == channel)?;
        let lost = self.rights.lost_seat(user, channel, seat.guest);
        lost.is_none().then_some(seat)
    }

    /// Is `user` in this channel?
    fn is_in(&self, user: UserId, channel: ChannelId) -> bool {
        self.seat_in(user, channel).is_some()
    }

    /// Is this very session in this channel? One that was replaced no longer
    /// acts from there.
    fn sits(&self, asker: Asker, channel: ChannelId) -> bool {
        let seat = self.seat_in(asker.who.user, channel);
        seat.is_some_and(|seat| seat.serial == asker.who.serial)
    }

    /// Removes these entries, the current ones included: they are no longer
    /// allowed (F541), or their channel is gone (F525).
    fn remove(&mut self, gone: &HashSet<PlaybackEntryId>, now: Duration) {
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
        let queues = self.queues.values().filter_map(Queue::deadline);
        queues.chain(self.supply_deadline()).min()
    }

    /// Everything that had to happen by itself until `now`, each at its own
    /// time: a late wake-up shifts nothing.
    pub(super) fn expire(&mut self, now: Duration) {
        while let Some(at) = self.supply_deadline().filter(|at| *at <= now) {
            self.expire_queues(at);
            self.supply_due(at);
        }
        self.expire_queues(now);
    }

    fn expire_queues(&mut self, now: Duration) {
        let supply = self.supply;
        for deck in self.decks() {
            while let Some(at) = self.due(deck, now) {
                self.change(deck, |queue| queue.expire(at, supply));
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

    /// The note of what was launched with the entry `launch` is this message
    /// (F539, F563); nothing to tell if it no longer plays.
    pub(super) fn noted(&mut self, launch: PlaybackEntryId, message: MessageId) {
        for (deck, queue) in &mut self.queues {
            if queue.noted(launch, message) {
                self.untold.current.insert(*deck);
            }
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
        let notes = queue.take_notes().map(|order| (deck, order));
        self.untold.notes.extend(notes);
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
