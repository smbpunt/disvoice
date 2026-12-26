//! Text of the displayed channel: kept parsed, formatted while writing
//! (F195, F196) and its spoilers revealed (F193).

use std::ops::Range;

use disvoice_protocol::{ChannelFormatting, MessageId};

use super::super::super::command::Command;
use super::super::super::composer::FormatButton;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::replies::cited;
use super::marked::marked;
use crate::state::PlaceInfo;
use crate::state::shown::written_quote;

impl AppModel {
    /// Keeps the parsed text of the loaded messages of the displayed channel (F190
    /// to F194, F200): called before each published screen, it only parses
    /// the new or edited messages, or all of them if the displayed channel or
    /// its formatting setting changed (F199, live toggle). The
    /// excerpts of the open pinned list follow (F218).
    pub(crate) fn sync_bodies(&mut self, states: &dyn ServerStates) {
        self.sync_pin_excerpts(states);
        self.sync_search_excerpts(states);
        self.sync_direct_excerpts(states);
        let Some((server, channel)) = self.current() else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        let Some(formatting) = state.place(channel).map(PlaceInfo::formatting) else {
            return;
        };
        let messages = state.messages(channel);
        self.bodies
            .sync((server, channel, formatting), messages.iter().copied());
        self.bodies.quotes.sync(
            formatting,
            messages
                .iter()
                .filter_map(|message| cited(message))
                .map(|(id, content)| {
                    let (body, spans) = written_quote(content);
                    (id, marked(body, spans))
                }),
        );
    }

    /// Toolbar button or composer shortcut,
    /// while writing as while editing a message
    /// (F195, F196); no effect in a channel without formatting (F200).
    pub(in crate::app::model) fn format(
        &mut self,
        button: FormatButton,
        selection: Range<usize>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.current_formatting(states) == Some(ChannelFormatting::Enabled) {
            self.composer.format(button, selection, &mut self.revisions);
        }
        Vec::new()
    }

    /// Formatting setting of the displayed channel (F199).
    pub(in crate::app::model) fn current_formatting(
        &self,
        states: &dyn ServerStates,
    ) -> Option<ChannelFormatting> {
        let (server, channel) = self.current()?;
        let state = states.state(server)?;
        state.place(channel).map(PlaceInfo::formatting)
    }

    /// Reveals a spoiler of a message of the displayed channel (F193).
    pub(in crate::app::model) fn reveal_spoiler(
        &mut self,
        id: MessageId,
        spoiler: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.sync_bodies(states);
        self.bodies.reveal(id, spoiler);
        Vec::new()
    }
}
