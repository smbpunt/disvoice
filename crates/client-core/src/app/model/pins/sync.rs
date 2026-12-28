//! Pages of the open list (F218): attached to their request, and
//! requested again when what they show may have changed. Only one
//! new request is on its way at a time: a change announced while
//! a page is awaited makes it due, and it goes out when nothing more
//! is awaited for the channel. Nothing stays "pending": each
//! request has its page or its refusal, and a cut forgets them all.

use disvoice_protocol::{ChannelId, ChatMessage, HistoryState};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::side::Side;
use super::PinsPanel;
use crate::servers::{RequestError, ServerId};
use crate::state::{PinAnswer, PinCursor, PinList, PinRefusal, PlacePins};

impl AppModel {
    /// List open on this channel of this server.
    pub(super) fn pin_list(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Option<&mut PinList> {
        let panel = self.side.shown.pins_mut()?;
        (panel.place() == (server, channel)).then_some(&mut panel.list)
    }

    /// Did the server say that no message I can read is pinned there (F218)?
    pub(super) fn nothing_pinned(
        &self,
        (server, channel): (ServerId, ChannelId),
        states: &dyn ServerStates,
    ) -> bool {
        states
            .state(server)
            .is_some_and(|state| state.place_pins(channel) == PlacePins::Nothing)
    }

    /// The last pinned message of the open list is gone, loaded or not: the
    /// list closes, with its button (F218).
    pub(super) fn close_without_pins(&mut self, states: &dyn ServerStates) {
        let place = self.side.shown.pins().map(PinsPanel::place);
        if place.is_some_and(|place| self.nothing_pinned(place, states)) {
            self.show_side(Side::Members);
        }
    }

    /// What the list open on this channel shows may have changed: its
    /// first page is requested again, right away if nothing is on
    /// its way, otherwise when what is on its way has arrived.
    pub(in super::super) fn pins_outdated(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Vec<Command> {
        let waiting = self.side.pins.waiting((server, channel));
        let Some(panel) = self.side.shown.pins_mut() else {
            return Vec::new();
        };
        if panel.place() != (server, channel) {
            return Vec::new();
        }
        if waiting {
            panel.reload_due = true;
            return Vec::new();
        }
        self.request_pins(None).into_iter().collect()
    }

    /// Nothing more on its way for the list: the due request goes out, or that
    /// of a list emptied of its loaded messages while older ones
    /// remain.
    pub(super) fn pins_settled(&mut self, server: ServerId, channel: ChannelId) -> Vec<Command> {
        if self.side.pins.waiting((server, channel)) {
            return Vec::new();
        }
        let due = self
            .side
            .shown
            .pins()
            .filter(|panel| panel.place() == (server, channel))
            .is_some_and(|panel| panel.reload_due || panel.list.exhausted());
        if due {
            self.request_pins(None).into_iter().collect()
        } else {
            Vec::new()
        }
    }

    /// Page `pins` received: attached to its request, shown if it answers
    /// the open list and is not outdated.
    pub(super) fn page_arrived(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        (messages, older): (&[ChatMessage], HistoryState),
    ) -> Vec<Command> {
        let newest = messages.iter().map(|message| message.id).max();
        let answer = self
            .side
            .pins
            .requests
            .get_mut(&server)
            .map_or(PinAnswer::Unexpected, |requests| {
                requests.answered(channel, newest)
            });
        if let (PinAnswer::Page(cursor), Some(list)) = (answer, self.pin_list(server, channel)) {
            list.page(cursor, messages, older);
        }
        self.pins_settled(server, channel)
    }

    /// Page refused. Only a refusal from the server says that no page
    /// will come; a cut is followed by its state change, which
    /// forgets all the requests. A refusal arriving after a page wrongly
    /// attached to it makes the list be requested again.
    pub(super) fn page_refused(
        &mut self,
        server: ServerId,
        (channel, cursor): (ChannelId, PinCursor),
        error: &RequestError,
    ) -> Vec<Command> {
        let RequestError::Rejected(_) = error else {
            return Vec::new();
        };
        let refusal = self
            .side
            .pins
            .requests
            .get_mut(&server)
            .map(|requests| requests.refused(channel, cursor));
        let mut commands = match refusal {
            Some(PinRefusal::Misread) => self.pins_outdated(server, channel),
            Some(PinRefusal::Known) | None => Vec::new(),
        };
        commands.extend(self.pins_settled(server, channel));
        commands
    }

    /// What the session sees changed (refreshed view, reconnection): the
    /// list open on this server is requested again.
    pub(super) fn reload_pins(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins_mut() else {
            return Vec::new();
        };
        let (at, channel) = panel.place();
        if at != server {
            return Vec::new();
        }
        panel.history = states
            .state(server)
            .and_then(|state| state.channel_history(channel));
        self.pins_outdated(server, channel)
    }

    /// New layout: if the history setting of the list's channel
    /// changed, it is requested again.
    pub(super) fn history_mode_changed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins() else {
            return Vec::new();
        };
        let (at, channel) = panel.place();
        let now = states
            .state(server)
            .and_then(|state| state.channel_history(channel));
        if at == server && now != panel.history {
            self.reload_pins(server, states)
        } else {
            Vec::new()
        }
    }
}
