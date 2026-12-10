//! Emojis et réactions du canal affiché (F203 à F210) : sélecteur, emoji
//! inséré ou mis en réaction, clic sur une pastille, « Retirer » d'un
//! admin, infobulle « qui a réagi », complétion `:nom:` et refus du
//! serveur. Les réactions elles-mêmes sont dans l'état du serveur
//! (`state/reactions.rs`) ; le serveur reste seul juge des droits et de
//! la limite à 5 emojis : le client ne refuse jamais un clic sur une
//! pastille.

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ClientMessage, Emoji, ErrorCode, MAX_REACTION_EMOJIS, MessageId,
    ReactionCount, Reactor, Role,
};

use super::super::command::{Command, Purpose};
use super::super::composer::Arrow;
use super::super::intent::{HoverSpot, PointerMove, ReactIntent};
use super::super::reactions::{Picker, PickerTarget, Reactors, TipKey};
use super::super::states::ServerStates;
use super::{AppModel, Slot};
use crate::i18n::{ConnectionText, ReactionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{Chip, ServerState};

impl AppModel {
    /// Action sur le sélecteur ou sur une pastille.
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
                let first = self.reacting.picker.as_ref().map(Picker::shown);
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

    /// Canal affiché, son état, et peut-on y écrire (serveur en ligne) ?
    fn shown_chat<'a>(
        &self,
        states: &'a dyn ServerStates,
    ) -> Option<(ServerId, ChannelId, &'a ServerState)> {
        let (server, channel) = self.current()?;
        let online = self.slot(server).is_some_and(Slot::is_online);
        let state = states.state(server)?;
        online.then_some((server, channel, state))
    }

    /// Ouvre le sélecteur, pour le brouillon ou pour un message chargé du
    /// canal affiché ; il remplace celui qui était ouvert.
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

    /// Emoji choisi : inséré dans le brouillon, ou envoyé en réaction ;
    /// le sélecteur se ferme. Un message qui porte déjà 5 emojis n'en
    /// reçoit pas de nouveau (F209) : seul un des siens part.
    fn pick_emoji(&mut self, emoji: Emoji, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        let target = match self.reacting.picker.as_ref() {
            Some(picker) if picker.place == (server, channel) => picker.target,
            Some(_) | None => return Vec::new(),
        };
        // Un nouvel emoji sur un message à 5 : rien, le sélecteur reste.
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
            // Le serveur juge aussi de la limite : un cinquième emoji arrivé
            // entre-temps fait refuser le sixième, avec le même texte.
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

    /// Clic sur une pastille : retire ma réaction si je l'ai mise, sinon
    /// l'ajoute (F207). Jamais refusé par le client, même à 5 emojis.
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

    /// « Retirer » d'une pastille, pour un admin (F210).
    fn clear_reaction(
        &mut self,
        message: MessageId,
        emoji: Emoji,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel, state)) = self.shown_chat(states) else {
            return Vec::new();
        };
        if state.role() != Role::Admin || chip(state, channel, message, emoji).is_none() {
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

    /// Le curseur entre sur une pastille ou son infobulle, ou en sort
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

    /// Une pastille a changé (`reaction_changed`, `reaction_cleared`) :
    /// son infobulle ouverte redemande qui a réagi ; fermée, ou si la
    /// pastille disparaît, elle est oubliée.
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

    /// Réponse `reactors` : gardée seulement pour l'infobulle de cette
    /// pastille.
    pub(super) fn reactors_arrived(
        &mut self,
        server: ServerId,
        message: MessageId,
        emoji: Emoji,
        (users, total): (&[Reactor], ReactionCount),
    ) -> Vec<Command> {
        let reactors = Reactors {
            names: users.iter().map(|user| user.nickname.to_string()).collect(),
            total: total.0,
        };
        let key = TipKey::new(server, message, emoji);
        if self.reacting.reactors_arrived(key, reactors) {
            vec![fetch_reactors(key)]
        } else {
            Vec::new()
        }
    }

    /// Demande « qui a réagi » refusée : l'infobulle le dit, et un nouveau
    /// survol redemande.
    pub(super) fn reactors_failed(&mut self, server: ServerId, message: MessageId, emoji: Emoji) {
        self.reacting
            .reactors_failed(TipKey::new(server, message, emoji));
    }

    /// Réaction refusée : le texte de F209 pour la limite, sinon la raison.
    pub(super) fn reaction_failed(&mut self, error: &RequestError) {
        let zone = self.zone;
        let error = error.clone();
        let limit = matches!(
            error,
            RequestError::Rejected(ErrorCode::ReactionLimitReached)
        );
        self.notice = Some(Translated::new(move |lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            if limit {
                reason
            } else {
                ReactionText::Failed(reason).text(lang)
            }
        }));
    }

    /// Frappe dans la recherche du sélecteur.
    pub(super) fn search_emoji(&mut self, text: String) {
        if let Some(picker) = self.reacting.picker.as_mut() {
            picker.searched(text);
        }
    }

    /// Mise en forme du canal affiché, pour savoir s'il a du code (F204).
    fn draft_formatting(&self, states: &dyn ServerStates) -> ChannelFormatting {
        self.current_formatting(states)
            .unwrap_or(ChannelFormatting::Disabled)
    }

    /// Entrée ou Tab (`validates`), ou Échap, sur la liste des emojis
    /// proposés (F204) ; `true` si elle était ouverte.
    pub(super) fn emoji_list_key(&mut self, validates: bool, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        if validates {
            self.composer
                .emoji_accept(None, formatting, &mut self.revisions)
        } else {
            self.composer.emoji_dismiss(formatting)
        }
    }

    /// Flèche dans la liste des emojis proposés ; `false` sans liste.
    pub(super) fn emoji_list_arrow(&mut self, arrow: Arrow, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        self.composer.emoji_arrow(arrow, formatting)
    }

    /// Clic sur un emoji proposé ; `false` sans liste.
    pub(super) fn emoji_list_pick(&mut self, index: usize, states: &dyn ServerStates) -> bool {
        let formatting = self.draft_formatting(states);
        self.composer
            .emoji_accept(Some(index), formatting, &mut self.revisions)
    }
}

/// Ce message est-il chargé dans ce canal ?
fn loaded(state: &ServerState, channel: ChannelId, message: MessageId) -> bool {
    state
        .messages(channel)
        .iter()
        .any(|known| known.id == message)
}

/// Ce message porte déjà 5 emojis, et `emoji` n'en est pas (F209).
fn at_limit(state: &ServerState, channel: ChannelId, message: MessageId, emoji: Emoji) -> bool {
    let chips = state.reactions(channel, message);
    chips.len() >= MAX_REACTION_EMOJIS && chips.iter().all(|chip| chip.emoji != emoji)
}

/// Pastille de cet emoji sous ce message, si elle existe.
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
