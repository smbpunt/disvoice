//! Emojis and reactions of the displayed channel (F203 to F210): picker, emoji
//! inserted or turned into a reaction, click on a pill, an admin's "Remove",
//! "who reacted" tooltip, `:name:` completion and server
//! refusal. The reactions themselves are in the server state
//! (`state/reactions.rs`); the server remains the only judge of rights and of
//! the 5-emoji limit: the client never refuses a click on a
//! pill.

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ClientMessage, Emoji, ErrorCode, MAX_REACTION_EMOJIS, MessageId,
    ReactionCount, Reactor,
};

use super::super::command::{Command, Purpose};
use super::super::composer::Arrow;
use super::super::intent::{HoverSpot, PointerMove, ReactIntent};
use super::super::reactions::{Picker, PickerTarget, Reactors, TipKey};
use super::super::states::ServerStates;
use super::blocking::is_forbidden;
use super::{AppModel, Slot};
use crate::i18n::{ChatText, ConnectionText, ReactionText};
use crate::servers::{RequestError, ServerId};
use crate::state::rights::ChannelAction;
use crate::state::{Chip, ServerState};

impl AppModel {
    /// Action on the picker or on a pill.
    pub(super) fn react(&mut self, action: ReactIntent, states: &dyn ServerStates) -> Vec<Command> {
        match action {
            ReactIntent::OpenForDraft => self.open_emoji_picker(PickerTarget::Draft, states),
            ReactIntent::OpenForMessage(id) => {
                self.open_emoji_picker(PickerTarget::Message(id), states)
            }
            ReactIntent::ClosePicker => {
                self.reacting.close_picker();
                Vec::new()
            }
            ReactIntent::ShowCategory(category) => {
                if let Some(picker) = self.reacting.picker.as_mut() {
                    picker.show(category, &mut self.revisions);
                }
                Vec::new()
            }
            ReactIntent::Pick(emoji) => self.pick_emoji(emoji, states),
            ReactIntent::PickFirst => {
                // Enter on the "GIF" tab picks nothing: a GIF goes with a click.
                let picker = self.reacting.picker.as_ref().filter(|open| !open.gifs());
                let first = picker.map(Picker::shown);
                match first.and_then(|shown| shown.first().copied()) {
                    Some(entry) => self.pick_emoji(entry.emoji, states),
                    None => Vec::new(),
                }
            }
            ReactIntent::Toggle(message, emoji) => self.toggle_reaction(message, emoji, states),
            ReactIntent::Clear(message, emoji) => self.clear_reaction(message, emoji, states),
            ReactIntent::Pointer(message, emoji, spot, moved) => {
                self.pointer(message, emoji, spot, moved, states)
            }
        }
    }

    /// Displayed channel, its state, and can one write there (server online)?
    fn shown_chat<'a>(
        &self,
        states: &'a dyn ServerStates,
    ) -> Option<(ServerId, ChannelId, &'a ServerState)> {
        let (server, channel) = self.current()?;
        let online = self.slot(server).is_some_and(Slot::is_online);
        let state = states.state(server)?;
        online.then_some((server, channel, state))
    }

    /// Opens the picker, for the draft or for a loaded message of the
    /// displayed channel; it replaces the one that was open.
    fn open_emoji_picker(
        &mut self,
        target: PickerTarget,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        if let PickerTarget::Message(id) = target
            && !loaded(state, channel, id)
        {
            return Vec::new();
        }
        self.reacting.picker = Some(Picker::new((server, channel), target, &mut self.revisions));
        Vec::new()
    }

    /// Emoji chosen: inserted into the draft, or sent as a reaction;
    /// the picker closes. A message that already carries 5 emojis does not
    /// get a new one (F209): only one of its own goes out.
    fn pick_emoji(&mut self, emoji: Emoji, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        let target = match self.reacting.picker.as_ref() {
            Some(picker) if picker.place == (server, channel) => picker.target,
            Some(_) | None => return Vec::new(),
        };
        // A new emoji on a message at 5: nothing, the picker stays.
        if let PickerTarget::Message(id) = target
            && at_limit(state, channel, id, emoji)
        {
            return Vec::new();
        }
        self.reacting.picker = None;
        match target {
            PickerTarget::Draft => {
                self.composer.insert_emoji(emoji, &mut self.revisions);
                Vec::new()
            }
            // The server also judges the limit: a fifth emoji that arrived
            // in the meantime makes the sixth refused, with the same text.
            PickerTarget::Message(id) if loaded(state, channel, id) => {
                vec![react_request(
                    server,
                    ClientMessage::AddReaction {
                        message_id: id,
                        emoji,
                    },
                )]
            }
            PickerTarget::Message(_) => Vec::new(),
        }
    }

    /// Click on a pill: removes my reaction if I put it, otherwise
    /// adds it (F207). Never refused by the client, even at 5 emojis.
    fn toggle_reaction(
        &mut self,
        message: MessageId,
        emoji: Emoji,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        let Some(chip) = chip(state, channel, message, emoji) else {
            return Vec::new();
        };
        // Mine always goes, even where nothing is added (F332, F336).
        if !chip.mine && !state.may_in(channel, ChannelAction::React) {
            return Vec::new();
        }
        let request = if chip.mine {
            ClientMessage::RemoveReaction {
                message_id: message,
                emoji,
            }
        } else {
            ClientMessage::AddReaction {
                message_id: message,
                emoji,
            }
        };
        vec![react_request(server, request)]
    }

    /// "Remove" on a pill, for an admin (F210).
    fn clear_reaction(
        &mut self,
        message: MessageId,
        emoji: Emoji,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        if !state.may_in(channel, ChannelAction::ClearReaction)
            || chip(state, channel, message, emoji).is_none()
        {
            return Vec::new();
        }
        vec![react_request(
            server,
            ClientMessage::ClearReaction {
                message_id: message,
                emoji,
            },
        )]
    }

    /// The cursor enters a pill or its tooltip, or leaves it
    /// (F208).
    fn pointer(
        &mut self,
        message: MessageId,
        emoji: Emoji,
        spot: HoverSpot,
        moved: PointerMove,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        let key = TipKey::new(server, message, emoji);
        if chip(state, channel, message, emoji).is_none() {
            return Vec::new();
        }
        if self.reacting.pointer(key, spot, moved) {
            vec![fetch_reactors(key)]
        } else {
            Vec::new()
        }
    }

    /// A pill changed (`reaction_changed`, `reaction_cleared`):
    /// its open tooltip requests who reacted again; closed, or if the
    /// pill disappears, it is forgotten.
    pub(super) fn reaction_moved(
        &mut self,
        server: ServerId,
        message: MessageId,
        emoji: Emoji,
        gone: bool,
    ) -> Vec<Command> {
        let key = TipKey::new(server, message, emoji);
        if self.reacting.reactions_changed(key, gone) {
            vec![fetch_reactors(key)]
        } else {
            Vec::new()
        }
    }

    /// `reactors` response: kept only for the tooltip of this
    /// pill.
    pub(super) fn reactors_arrived(
        &mut self,
        server: ServerId,
        message: MessageId,
        emoji: Emoji,
        (users, total): (&[Reactor], ReactionCount),
    ) -> Vec<Command> {
        let reactors = Reactors {
            people: users.to_vec(),
            total: total.0,
        };
        let key = TipKey::new(server, message, emoji);
        if self.reacting.reactors_arrived(key, reactors) {
            vec![fetch_reactors(key)]
        } else {
            Vec::new()
        }
    }

    /// "Who reacted" request refused: the tooltip says so, and a new
    /// hover requests again.
    pub(super) fn reactors_failed(&mut self, server: ServerId, message: MessageId, emoji: Emoji) {
        self.reacting
            .reactors_failed(TipKey::new(server, message, emoji));
    }

    /// Reaction refused: the text of F209 for the limit, otherwise the reason.
    pub(super) fn reaction_failed(&mut self, error: &RequestError) {
        let zone = self.zone;
        let reason = ConnectionText::Request(error.clone(), zone);
        if *error == RequestError::Rejected(ErrorCode::ReactionLimitReached) {
            self.say(|_| &reason);
        } else if is_forbidden(error) {
            self.say(|lang| ReactionText::Failed(ChatText::CannotReact.text(lang)));
        } else {
            self.say(|lang| ReactionText::Failed(reason.text(lang)));
        }
    }

    /// Typing in the picker's search.
    pub(super) fn search_emoji(&mut self, text: String) {
        if let Some(picker) = self.reacting.picker.as_mut() {
            picker.searched(text);
        }
    }

    /// Formatting of the displayed channel, to know whether it has code (F204).
    fn draft_formatting(&self, states: &dyn ServerStates) -> ChannelFormatting {
        self.current_formatting(states)
            .unwrap_or(ChannelFormatting::Disabled)
    }

    /// Enter or Tab (`validates`), or Esc, on the list of proposed
    /// emojis (F204); `true` if it was open.
    pub(super) fn emoji_list_key(&mut self, validates: bool, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        if validates {
            self.composer
                .emoji_accept(None, formatting, &mut self.revisions)
        } else {
            self.composer.emoji_dismiss(formatting)
        }
    }

    /// Arrow in the list of proposed emojis; `false` without a list.
    pub(super) fn emoji_list_arrow(&mut self, arrow: Arrow, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        self.composer.emoji_arrow(arrow, formatting)
    }

    /// Click on a proposed emoji; `false` without a list.
    pub(super) fn emoji_list_pick(&mut self, index: usize, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        self.composer
            .emoji_accept(Some(index), formatting, &mut self.revisions)
    }
}

/// Is this message loaded in this channel?
fn loaded(state: &ServerState, channel: ChannelId, message: MessageId) -> bool {
    state
        .messages(channel)
        .iter()
        .any(|known| known.id == message)
}

/// This message already carries 5 emojis, and `emoji` is not one (F209).
fn at_limit(state: &ServerState, channel: ChannelId, message: MessageId, emoji: Emoji) -> bool {
    let chips = state.reactions(channel, message);
    chips.len() >= MAX_REACTION_EMOJIS && chips.iter().all(|chip| chip.emoji != emoji)
}

/// Pill of this emoji under this message, if it exists.
fn chip(state: &ServerState, channel: ChannelId, message: MessageId, emoji: Emoji) -> Option<Chip> {
    state
        .reactions(channel, message)
        .iter()
        .find(|chip| chip.emoji == emoji)
        .copied()
}

fn react_request(server: ServerId, message: ClientMessage) -> Command {
    Command::Request {
        server,
        message,
        purpose: Purpose::React,
    }
}

fn fetch_reactors(key: TipKey) -> Command {
    Command::Request {
        server: key.server,
        message: ClientMessage::FetchReactors {
            message_id: key.message,
            emoji: key.emoji,
        },
        purpose: Purpose::Reactors(key.message, key.emoji),
    }
}
