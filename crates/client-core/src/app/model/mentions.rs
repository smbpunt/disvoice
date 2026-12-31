//! Interface-side mentions: nicknames proposed when `@` is typed and
//! keys of their list (F113), sound played when a message mentions me
//! (F115). Who is mentioned is said by the server (`mentions` of the
//! message); the client only proposes text and signals it.

use disvoice_protocol::{ChannelId, ChatMessage, EVERYONE_MENTION};

use super::super::command::Command;
use super::super::composer::Arrow;
use super::super::intent::{Field, Intent};
use super::super::states::ServerStates;
use super::AppModel;
use crate::state::rights::ChannelAction;
use crate::state::{PlaceInfo, ServerState};

/// Nicknames proposed in a channel: online users and authors of the
/// loaded messages, except oneself; `all` for
/// whoever may mention everyone (F114). In a
/// conversation, its other participants only, never `all` (F316).
pub(crate) fn candidates(state: &ServerState, channel: ChannelId) -> Vec<String> {
    let me = state.user_id();
    if let Some(PlaceInfo::Conversation(conversation)) = state.place(channel) {
        return conversation
            .participants()
            .iter()
            .filter(|participant| participant.user_id != me)
            .map(|participant| participant.nickname.to_string())
            .collect();
    }
    let online = state
        .users()
        .iter()
        .filter(|user| user.user_id != me)
        .map(|user| user.nickname.to_string());
    let messages = state.messages(channel);
    let authors = messages
        .iter()
        .filter(|message| message.author_id != me)
        .map(|message| message.author_nickname.to_string());
    let everyone = state
        .may_in(channel, ChannelAction::MentionEveryone)
        .then(|| EVERYONE_MENTION.to_owned());
    online.chain(authors).chain(everyone).collect()
}

/// Does this message, received live, mention me? Never one's own, even
/// with `@all`.
pub(crate) fn mentions_me(state: &ServerState, message: &ChatMessage) -> bool {
    message.author_id != state.user_id() && message.mentions.mentions(state.user_id())
}

impl AppModel {
    /// Nicknames proposed in the displayed channel.
    pub(crate) fn mention_candidates(&self, states: &dyn ServerStates) -> Vec<String> {
        self.current()
            .and_then(|(server, channel)| Some(candidates(states.state(server)?, channel)))
            .unwrap_or_default()
    }

    /// Enter or Tab in the composer validates the chosen nickname (or emoji,
    /// F204) or command (F529), and Esc closes the list, when it is open
    /// (F113); `true` if the action served the list. The emoji list
    /// goes first.
    pub(super) fn handled_by_suggestions(
        &mut self,
        intent: &Intent,
        states: &dyn ServerStates,
    ) -> bool {
        let validates = matches!(
            intent,
            Intent::Submit(Field::Composer) | Intent::FocusNext(Field::Composer)
        );
        let closes = *intent == Intent::Cancel && self.nothing_over_the_chat();
        if (validates || closes) && self.command_list_key(validates, states) {
            return true;
        }
        if self.commands_only() {
            return false;
        }
        if (validates || closes) && self.emoji_list_key(validates, states) {
            return true;
        }
        if (!validates && !closes) || !self.composer.mentioning() {
            return false;
        }
        let candidates = self.mention_candidates(states);
        if validates {
            self.composer.accept(None, &candidates, &mut self.revisions)
        } else {
            self.composer.dismiss(&candidates)
        }
    }

    /// Enter, Tab (`validates`) or Esc in the list of the commands (F529);
    /// `false` without a list.
    fn command_list_key(&mut self, validates: bool, states: &dyn ServerStates) -> bool {
        let offered = self.commands_here(states);
        if validates {
            self.composer
                .command_accept(None, &offered, &mut self.revisions)
        } else {
            self.composer.command_dismiss(&offered)
        }
    }

    /// A command is written: its `@` and `:` open no list (F514).
    fn commands_only(&self) -> bool {
        self.current()
            .is_some_and(|place| self.writes_command(place))
    }

    /// Up or down arrow in the composer (F113).
    pub(super) fn arrow(
        &mut self,
        field: Field,
        arrow: Arrow,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if field != Field::Composer {
            return Vec::new();
        }
        if self.search_arrow(arrow, states) {
            return Vec::new();
        }
        let offered = self.commands_here(states);
        if self.composer.command_arrow(arrow, &offered) || self.commands_only() {
            return Vec::new();
        }
        if !self.emoji_list_arrow(arrow, states) {
            let candidates = self.mention_candidates(states);
            self.composer.arrow(arrow, &candidates);
        }
        Vec::new()
    }

    /// Cursor position reported by a field; only the composer
    /// keeps it (F113).
    pub(super) fn caret(&mut self, field: Field, caret: usize) -> Vec<Command> {
        if field == Field::Composer {
            self.composer.moved(caret);
        }
        Vec::new()
    }

    /// Click on a proposed nickname (F113).
    pub(super) fn pick_suggestion(
        &mut self,
        index: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let offered = self.commands_here(states);
        let taken = self
            .composer
            .command_accept(Some(index), &offered, &mut self.revisions);
        if taken || self.commands_only() || self.emoji_list_pick(index, states) {
            return Vec::new();
        }
        let candidates = self.mention_candidates(states);
        self.composer
            .accept(Some(index), &candidates, &mut self.revisions);
        Vec::new()
    }

    /// Nothing is open over the chat: Esc is addressed to it.
    pub(super) fn nothing_over_the_chat(&self) -> bool {
        self.modals.front().is_none()
            && self.form.is_none()
            && self.panel.is_none()
            && self.reacting.picker.is_none()
    }
}
