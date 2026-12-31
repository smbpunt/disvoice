//! The requests of the sessions on the queues, pure logic: each is checked by
//! `rights::playback`, then acts on one queue.

use std::time::Duration;

use disvoice_protocol::{ErrorCode, PlaybackAction, PlaybackEntryId};

use super::Playbacks;
use crate::playback::handle::{Asker, Deck, Order, Played};
use crate::playback::model::Outcome;
use crate::playback::reports::{Finding, Word};
use crate::rights::playback::{
    Clearing, may_clear, may_reorder, may_stop, passes_alone, sees_queue,
};

impl Playbacks {
    /// Runs a request.
    pub(in crate::playback) fn run(
        &mut self,
        asker: Asker,
        order: Order,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        match order {
            Order::Control { entry_id, action } => self.control(asker, entry_id, action, now),
            Order::Move { entry_id, before } => self.move_entry(asker, entry_id, before),
            Order::Clear(deck) => self.clear(asker, deck),
            Order::Stop(deck) => {
                if !may_stop(asker.powers) {
                    return Err(ErrorCode::Forbidden);
                }
                self.change(deck, |_| Outcome::Over);
                Ok(())
            }
            Order::Watch { entry_id } => self.watch(asker, entry_id, now),
            Order::Unwatch { entry_id } => {
                self.unwatch(asker, entry_id, now);
                Ok(())
            }
            Order::Plays { entry_id, played } => self.plays(asker, entry_id, played, now),
            Order::Refuses { entry_id, finding } => self.refuses(asker, entry_id, finding, now),
            Order::Fetch { channel } => {
                if !sees_queue(asker.powers, self.sits(asker, channel)) {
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
        let Some((deck, requester)) = self.find(entry_id) else {
            return Ok(());
        };
        self.check_control(asker, deck.channel, requester)?;
        self.try_change(deck, |queue| {
            if queue.is_current(entry_id) {
                return queue.control(action, now);
            }
            Ok(match action {
                PlaybackAction::Remove => {
                    queue.remove_waiting(|entry| entry.shown.entry_id == entry_id)
                }
                PlaybackAction::Pause { .. }
                | PlaybackAction::Resume { .. }
                | PlaybackAction::Seek { .. }
                | PlaybackAction::Skip
                | PlaybackAction::SetSpeed { .. } => Outcome::Unchanged,
            })
        })
    }

    /// F562: within the queue of the entry; the current one does not move, nor
    /// does anything move before it.
    fn move_entry(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        before: Option<PlaybackEntryId>,
    ) -> Result<(), ErrorCode> {
        // First of all: a member learns nothing of the entries they name.
        if !may_reorder(asker.powers) {
            return Err(ErrorCode::Forbidden);
        }
        if let Some((deck, _)) = self.find(entry_id) {
            self.change(deck, |queue| queue.move_before(entry_id, before));
        }
        Ok(())
    }

    /// F524: the current entry goes on.
    fn clear(&mut self, asker: Asker, deck: Deck) -> Result<(), ErrorCode> {
        let clearing = may_clear(asker.powers, self.sits(asker, deck.channel));
        let clearing = clearing.ok_or(ErrorCode::Forbidden)?;
        self.change(deck, |queue| {
            queue.remove_waiting(|entry| match clearing {
                Clearing::All => true,
                Clearing::Own => entry.shown.requester.user_id == asker.who.user,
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
        let Some(deck) = self.current_deck(asker, entry_id)? else {
            return Ok(());
        };
        self.try_change(deck, |queue| queue.watch(asker.who.user, now))
    }

    /// Nothing to refuse: whoever does not watch changes nothing.
    fn unwatch(&mut self, asker: Asker, entry_id: PlaybackEntryId, now: Duration) {
        if let Ok(Some(deck)) = self.current_deck(asker, entry_id) {
            self.change(deck, |queue| queue.unwatch(asker.who.user, now));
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
        let Some(deck) = self.current_deck(asker, entry_id)? else {
            return Ok(());
        };
        let seen = (played.length, played.position);
        self.try_change(deck, |queue| queue.plays(asker.who.user, seen, now))
    }

    /// F536: only from someone who watches the entry; the word of its
    /// requester or of an admin is enough.
    fn refuses(
        &mut self,
        asker: Asker,
        entry_id: PlaybackEntryId,
        finding: Finding,
        now: Duration,
    ) -> Result<(), ErrorCode> {
        let Some(deck) = self.current_deck(asker, entry_id)? else {
            return Ok(());
        };
        let user = asker.who.user;
        self.try_change(deck, |queue| {
            let requester = queue.current().shown.requester.user_id;
            let word = match passes_alone(asker.powers, user, requester) {
                true => Word::Decides,
                false => Word::Counts,
            };
            queue.refused(user, (finding, word), now)
        })
    }
}
