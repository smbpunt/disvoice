//! Home (F153, F167 to F171): open the server of a card on its
//! most active channel, open the room of a mention, join a voice
//! room, expand "Talking about you", and the date of the last visit,
//! kept in `interface.json` for the greeting sentence only.
//! The home itself is displayed through navigation (F164).

use disvoice_protocol::{ChannelId, Timestamp};

use super::super::command::Command;
use super::super::home;
use super::super::home::visit::{self, LastVisit};
use super::super::states::ServerStates;
use super::super::time::TimeZoneChoice;
use super::{AppModel, Pane, Screen};
use crate::servers::ServerId;

/// What the home keeps between two screens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HomeMemory {
    /// "See the other {n} mentions" was clicked (F170); forgotten on
    /// returning to the home.
    pub(crate) expanded: bool,
    /// Previous visit, read at launch; none on the very first.
    previous_visit: Option<Timestamp>,
    /// Instant of launch, from which the previous visit is seen.
    launched_at: Option<Timestamp>,
}

impl HomeMemory {
    /// Last visit, seen since launch (F167).
    pub(crate) fn last_visit(&self, zone: TimeZoneChoice) -> Option<LastVisit> {
        visit::last_visit(self.previous_visit?, self.launched_at?, zone)
    }
}

impl AppModel {
    /// Launch at instant `now` (F167): the previous visit is kept
    /// for the sentence, and `now` becomes the last recorded visit.
    pub(crate) fn visit_started(&mut self, now: Timestamp) -> Vec<Command> {
        self.home.previous_visit = self.interface.last_visit;
        self.home.launched_at = Some(now);
        self.visit_recorded(now)
    }

    /// Closing at instant `now`: it becomes the last visit.
    pub(crate) fn visit_recorded(&mut self, now: Timestamp) -> Vec<Command> {
        self.interface.last_visit = Some(now);
        vec![Command::SaveVisit(self.interface.clone())]
    }

    /// Home card (F153): the server opens on its place, channel or
    /// direct message (F324), that has the most personal mentions, then
    /// `@all`, then unreads, then the first of the list. Without a known state (server disconnected
    /// in the meantime) or with nothing left to read, it opens as from
    /// "Your servers".
    pub(super) fn open_home_card(
        &mut self,
        id: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(id) else {
            return self.select_server(id, states);
        };
        let best = home::best_channel(home::places_in_list_order(
            state,
            self.interface.reply_notice,
        ));
        let Some(slot) = self.slot_mut(id) else {
            return Vec::new();
        };
        if let Some(best) = best {
            slot.show(best, Pane::Chat);
        }
        self.select_server(id, states)
    }

    /// Entry of "Talking about you" (F170): the server opens on this
    /// room; the server's remembered room, left without having been shown,
    /// is not marked as read.
    pub(super) fn open_home_channel(
        &mut self,
        id: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.remember_channel(id, channel, states);
        self.select_server(id, states)
    }

    /// "Join", "Join the call" or "Back to the call" (F169,
    /// F171): the server opens on the voice room, joined if it is not
    /// already; no text room is marked as read along the way.
    pub(super) fn join_from_home(
        &mut self,
        id: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.slot(id).is_none() {
            return Vec::new();
        }
        self.remember_channel(id, channel, states);
        if let Some(slot) = self
            .slot_mut(id)
            .filter(|slot| slot.channel == Some(channel))
        {
            slot.show(channel, Pane::Call);
        }
        self.screen = Screen::Server(id);
        self.ensure_channel(id, states);
        // `join_voice` shows the room (history, read) then joins it;
        // already joined or impossible to join, it is only shown.
        let joined = if states.active_voice() == Some((id, channel)) {
            Vec::new()
        } else {
            self.join_voice(channel, states)
        };
        if joined.is_empty() {
            self.refresh_current(states)
        } else {
            joined
        }
    }

    /// Place to show on opening the server, room or conversation, if it
    /// still exists.
    fn remember_channel(&mut self, id: ServerId, channel: ChannelId, states: &dyn ServerStates) {
        let exists = states
            .state(id)
            .is_some_and(|state| state.has_place(channel));
        if let Some(slot) = self.slot_mut(id).filter(|_| exists) {
            slot.show(channel, Pane::Chat);
        }
    }

    /// "See the other {n} mentions" (F170).
    pub(super) fn show_all_mentions(&mut self) -> Vec<Command> {
        self.home.expanded = true;
        Vec::new()
    }
}
