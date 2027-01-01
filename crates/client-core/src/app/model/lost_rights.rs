//! A right taken away while I use it (F607): what was open for it closes at
//! once. What I typed stays: the draft, its files and its reply wait behind the
//! sentence that replaces the composer, and come back with the right.

use super::super::reactions::PickerTarget;
use super::super::states::ServerStates;
use super::AppModel;
use crate::state::rights::{ChannelAction, ServerRight};

impl AppModel {
    /// After each event: the emoji picker of a draft or of a message and
    /// the member picker go with the right that opened them. An open card asks
    /// the server again (`card_event`).
    pub(super) fn settle_lost_rights(&mut self, states: &dyn ServerStates) {
        if self.picker_without_right(states) {
            self.reacting.close_picker();
        }
        let invites = self.picker().is_some_and(|picker| {
            let state = states.state(picker.server);
            state.is_some_and(|state| !state.may(ServerRight::SeeMembers))
        });
        if invites {
            self.close_panel();
        }
    }

    /// Is the emoji picker open for what I may no longer do there?
    fn picker_without_right(&self, states: &dyn ServerStates) -> bool {
        let Some(picker) = &self.reacting.picker else {
            return false;
        };
        let (server, channel) = picker.place;
        let needed = match picker.target {
            PickerTarget::Draft => ChannelAction::Write,
            PickerTarget::Message(_) => ChannelAction::React,
        };
        let state = states.state(server);
        state.is_some_and(|state| !state.may_in(channel, needed))
    }
}
