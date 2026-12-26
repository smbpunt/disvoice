//! What every voice channel plays, and who is seated where, pure logic: each
//! request is checked here (`rights::playback`), then acts on the queue of
//! its channel (`model`). What there is to tell is gathered in [`Untold`],
//! that the task sends.
//!
//! An entry that is over, or no longer the current one, makes a request
//! succeed without effect: it only came too late.

mod told;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ErrorCode, Nickname, PlaybackAction, PlaybackEntryId, PlaybackVolume, QueuePlace,
    UserId,
};

pub(super) use told::Untold;

use super::entry::Entry;
use super::handle::{Asker, Launched, NewEntry, Order, Played};
use super::model::{ChannelQueue, Outcome, QueueFull};
use super::notes::NoteOrigin;
use crate::rights::playback::{Clearing, may_clear, may_control, may_stop, sees_queue};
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

/// Queues of the voice channels, owned by the task.
#[derive(Debug, Default)]
pub(super) struct Playbacks {
    seats: HashMap<UserId, Seat>,
    queues: BTreeMap<ChannelId, ChannelQueue>,
    /// Entries launched since the start of the server.
    launched: u64,
    untold: Untold,
}

impl Playbacks {
    /// This session is seated in this channel: it learns what plays there
    /// (F543), and a queue left alone goes on (F525).
    pub(super) fn seated(&mut self, who: Participant, channel: ChannelId, now: Duration) {
        let Participant { user, serial } = who;
        self.left(user, now);
        self.seats.insert(user, Seat { channel, serial });
        self.change(channel, |queue| queue.joined(now));
        self.untold.asked.push((user, channel));
    }

    /// `user` left voice, and what they watched with it.
    pub(super) fn left(&mut self, user: UserId, now: Duration) {
        let Some(Seat { channel, .. }) = self.seats.remove(&user) else {
            return;
        };
        self.change(channel, |queue| queue.unwatch(user, now));
        if self.present(channel).is_empty() {
            self.change(channel, |queue| queue.emptied(now));
        }
    }

    /// Those who are in this channel.
    pub(super) fn present(&self, channel: ChannelId) -> Vec<UserId> {
        let seats = self.seats.iter();
        let there = seats.filter(|(_, seat)| seat.channel == channel);
        there.map(|(user, _)| *user).collect()
    }

    /// Adds an entry already resolved, whose right was checked, at the end of
    /// the queue of its channel; its place there.
    pub(super) fn add(&mut self, new: NewEntry, now: Duration) -> Result<QueuePlace, AddRefusal> {
        let NewEntry { channel, .. } = new;
        if !self.is_in(new.requester.user_id, channel) {
            return Err(AddRefusal::NotInChannel);
        }
        let id = PlaybackEntryId::new(self.launched + 1).map_err(|_| QueueFull)?;
        let entry = Entry {
            origin: Some(NoteOrigin::new(new.requester.user_id, new.text_channel)),
            shown: new.shown(id),
        };
        let (place, outcome) = match self.queues.get_mut(&channel) {
            Some(queue) => (queue.add(entry)?, Outcome::Queue),
            None => {
                let queue = ChannelQueue::starting(entry, now);
                self.queues.insert(channel, queue);
                (QueuePlace::new(0).map_err(|_| QueueFull)?, Outcome::Next)
            }
        };
        self.launched += 1;
        self.change(channel, |_| outcome);
        Ok(place)
    }

    /// Runs a request.
    pub(super) fn run(
        &mut self,
        asker: Asker,
        order: Order,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        match order {
            Order::Control { entry_id, action } => self.control(asker, entry_id, action, now),
            Order::SetVolume { channel, volume } => self.set_volume(asker, channel, volume),
            Order::Clear { channel } => self.clear(asker, channel),
            Order::Stop { channel } => {
                if !may_stop(asker.role) {
                    return Err(ErrorCode::Forbidden);
                }
                self.change(channel, |_| Outcome::Over);
                Ok(())
            }
            Order::Watch { entry_id } => self.watch(asker, entry_id, now),
            Order::Unwatch { entry_id } => {
                self.unwatch(asker, entry_id, now);
                Ok(())
            }
            Order::Plays { entry_id, played } => self.plays(asker, entry_id, played, now),
            Order::Fetch { channel } => {
                if !sees_queue(asker.role, self.sits(asker, channel)) {
                    return Err(ErrorCode::Forbidden);
                }
                self.untold.asked.push((asker.who.user, channel));
                Ok(())
            }
        }
    }

    /// F522, F523.
    fn control(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        action: PlaybackAction,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some((channel, requester)) = self.find(entry_id) else {
            return Ok(());
        };
        self.check_control(asker, channel, requester)?;
        self.try_change(channel, |queue| {
            if queue.is_current(entry_id) {
                return queue.control(action, now);
            }
            Ok(match action {
                PlaybackAction::Remove => queue.remove_waiting(|entry| entry.entry_id == entry_id),
                PlaybackAction::Pause { .. }
                | PlaybackAction::Resume { .. }
                | PlaybackAction::Seek { .. }
                | PlaybackAction::Skip
                | PlaybackAction::SetSpeed { .. } => Outcome::Unchanged,
            })
        })
    }

    /// F526: set by who controls the current entry; nothing to set while
    /// nothing plays.
    fn set_volume(
        &mut self,
        asker: Asker,
        channel: ChannelId,
        volume: PlaybackVolume,
    ) -> Result<(), ErrorCode> {
        match self.queues.get(&channel) {
            Some(queue) => {
                let requester = queue.current().requester.user_id;
                self.check_control(asker, channel, requester)?;
            }
            None if sees_queue(asker.role, self.sits(asker, channel)) => {}
            None => return Err(ErrorCode::Forbidden),
        }
        self.change(channel, |queue| queue.set_volume(volume));
        Ok(())
    }

    /// F524: the current entry goes on.
    fn clear(&mut self, asker: Asker, channel: ChannelId) -> Result<(), ErrorCode> {
        let clearing = may_clear(asker.role, self.sits(asker, channel));
        let clearing = clearing.ok_or(ErrorCode::Forbidden)?;
        self.change(channel, |queue| {
            queue.remove_waiting(|entry| match clearing {
                Clearing::All => true,
                Clearing::Own => entry.requester.user_id == asker.who.user,
            })
        });
        Ok(())
    }

    /// F534: from the channel of the entry only.
    fn watch(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.current_channel(asker, entry_id)? else {
            return Ok(());
        };
        self.try_change(channel, |queue| queue.watch(asker.who.user, now))
    }

    /// Nothing to refuse: whoever does not watch changes nothing.
    fn unwatch(&mut self, asker: Asker, entry_id: PlaybackEntryId, now: Duration) {
        if let Ok(Some(channel)) = self.current_channel(asker, entry_id) {
            self.change(channel, |queue| queue.unwatch(asker.who.user, now));
        }
    }

    /// F534: only from someone who watches the entry.
    fn plays(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        played: Played,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(channel) = self.current_channel(asker, entry_id)? else {
            return Ok(());
        };
        let seen = (played.length, played.position);
        self.try_change(channel, |queue| queue.plays(asker.who.user, seen, now))
    }

    /// The channel where this entry is the current one, for someone seated
    /// there; `None` if the entry is over or waits, `invalid_state` for
    /// someone who is not in its channel.
    fn current_channel(
        &self,
        asker: Asker,
        entry_id: PlaybackEntryId,
    ) -> Result<Option<ChannelId>, ErrorCode> {
        let Some((channel, _)) = self.find(entry_id) else {
            return Ok(None);
        };
        if !self.sits(asker, channel) {
            return Err(ErrorCode::InvalidState);
        }
        let queue = self.queues.get(&channel);
        let current = queue.is_some_and(|queue| queue.is_current(entry_id));
        Ok(current.then_some(channel))
    }

    /// Channel and requester of an entry that plays or waits.
    fn find(&self, entry_id: PlaybackEntryId) -> Option<(ChannelId, UserId)> {
        let found = |launched: &Launched| launched.entry_id == entry_id;
        let launched = self.launched().find(found)?;
        Some((launched.channel, launched.requester))
    }

    /// Every entry that plays or waits, in every channel.
    pub(super) fn launched(&self) -> impl Iterator<Item = Launched> {
        self.queues.iter().flat_map(|(channel, queue)| {
            queue.entries().map(|entry| Launched {
                entry_id: entry.entry_id,
                channel: *channel,
                requester: entry.requester.user_id,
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
        let channels: Vec<ChannelId> = self.queues.keys().copied().collect();
        for channel in channels {
            self.change(channel, |queue| {
                queue.remove(|entry| gone.contains(&entry.entry_id), now)
            });
        }
    }

    /// `user` is to be told what plays everywhere, and that nothing plays any
    /// more in those of the `held` channels that stopped.
    pub(super) fn tell_all(&mut self, user: UserId, held: Vec<ChannelId>) {
        let playing = self.queues.keys().copied();
        self.untold.all.push((user, playing.chain(held).collect()));
    }

    /// `user` has a new nickname.
    pub(super) fn rename(&mut self, user: UserId, nickname: &Nickname) {
        for queue in self.queues.values_mut() {
            queue.rename(user, nickname);
        }
    }

    /// When something happens by itself, in any channel.
    pub(super) fn deadline(&self) -> Option<Duration> {
        self.queues
            .values()
            .filter_map(ChannelQueue::deadline)
            .min()
    }

    /// Everything that had to happen by itself until `now`, each at its own
    /// time: a late wake-up shifts nothing.
    pub(super) fn expire(&mut self, now: Duration) {
        let channels: Vec<ChannelId> = self.queues.keys().copied().collect();
        for channel in channels {
            while let Some(at) = self.due(channel, now) {
                self.change(channel, |queue| queue.expire(at));
            }
        }
    }

    fn due(&self, channel: ChannelId, now: Duration) -> Option<Duration> {
        let deadline = self.queues.get(&channel)?.deadline()?;
        (deadline <= now).then_some(deadline)
    }

    /// Changes the queue of this channel, if it plays something, and keeps
    /// what there is to tell.
    fn change(&mut self, channel: ChannelId, change: impl FnOnce(&mut ChannelQueue) -> Outcome) {
        // Without a refusal to give, there is nothing to return.
        let _ = self.try_change(channel, |queue| Ok(change(queue)));
    }

    fn try_change(
        &mut self,
        channel: ChannelId,
        change: impl FnOnce(&mut ChannelQueue) -> Result<Outcome, ErrorCode>,
    ) -> Result<(), ErrorCode> {
        let Some(queue) = self.queues.get_mut(&channel) else {
            return Ok(());
        };
        let outcome = change(queue)?;
        self.untold.notes.extend(queue.take_note());
        let untold = &mut self.untold;
        match outcome {
            Outcome::Unchanged => {}
            Outcome::Current => {
                untold.current.insert(channel);
            }
            Outcome::Queue => {
                untold.queues.insert(channel);
            }
            Outcome::Next | Outcome::Over => {
                untold.current.insert(channel);
                untold.queues.insert(channel);
            }
        }
        if outcome == Outcome::Over {
            self.queues.remove(&channel);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
