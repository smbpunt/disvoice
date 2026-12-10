//! Canaux et chat : canal affiché (F06, F11), historique par pages de 50
//! en remontant (F32), envoi, modification et suppression (F30, F33, F34),
//! marquage comme lu (F35), texte analysé gardé et spoilers révélés
//! (F190 à F194, F200).

use std::ops::Range;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChannelKind, ClientMessage, HistoryAnchor, MessageId, Role,
};

use super::super::command::{Command, Purpose};
use super::super::composer::{FormatButton, Outgoing, SentReply};
use super::super::states::ServerStates;
use super::jump::fetch;
use super::{AppModel, Pane, Slot};
use crate::i18n::{ChatText, ConnectionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

impl AppModel {
    /// Affiche le chat d'un canal du serveur affiché, salon vocal compris :
    /// l'appel continue, réduit à sa barre (F184).
    pub(super) fn select_channel(
        &mut self,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let exists = states
            .state(server)
            .is_some_and(|state| state.has_channel(channel));
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !exists {
            return Vec::new();
        }
        slot.show(channel, Pane::Chat);
        self.refresh_current(states)
    }

    /// Donne un canal affiché au serveur s'il n'en a pas (ou plus) : le
    /// premier canal texte, sinon le premier canal.
    pub(super) fn ensure_channel(&mut self, server: ServerId, states: &dyn ServerStates) {
        let Some(state) = states.state(server) else {
            return;
        };
        let Some(slot) = self.slot_mut(server) else {
            return;
        };
        let channels = state.channels();
        if slot
            .channel
            .is_some_and(|current| channels.iter().any(|channel| channel.id == current))
        {
            return;
        }
        slot.channel = channels
            .iter()
            .find(|channel| channel.kind == ChannelKind::Text)
            .or_else(|| channels.first())
            .map(|channel| channel.id);
        slot.pane = Pane::Chat;
        slot.fetched.clear();
    }

    /// Canal affiché : première page d'historique si elle n'a pas été
    /// demandée, puis marquage comme lu, sauf derrière la vue d'appel, qui
    /// cache son chat (F181).
    pub(super) fn refresh_current(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let hidden = self.call_shown(states);
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !slot.is_online() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if slot.fetched.insert(channel) && !state.history_complete(channel) {
            slot.loading.insert(channel);
            commands.push(fetch_older(server, channel, state));
        }
        if !hidden && self.sees_latest(server, channel, state) {
            commands.extend(mark_read(server, channel, state));
        }
        commands
    }

    /// Page d'historique précédente du canal affiché (F32).
    pub(super) fn load_older(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        // Pendant un saut, la page attendue est celle du saut (F214).
        let jumping = self.thread.awaiting().is_some();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        let busy = jumping || slot.loading.contains(&channel) || state.history_complete(channel);
        if busy || !slot.is_online() {
            return Vec::new();
        }
        slot.loading.insert(channel);
        slot.fetched.insert(channel);
        vec![fetch_older(server, channel, state)]
    }

    pub(super) fn send_draft(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let connected = self.slot(server).is_some_and(Slot::is_online);
        if !connected || states.state(server).is_none() {
            self.notice = Some(Translated::new(|lang| ChatText::NotConnected.text(lang)));
            return Vec::new();
        }
        let (message, purpose) = match self.composer.take(&mut self.revisions) {
            None => return Vec::new(),
            Some(Outgoing::New(body)) => (
                ClientMessage::SendMessage {
                    channel_id: channel,
                    body: body.clone(),
                    reply_to: None,
                },
                Purpose::Send(body),
            ),
            Some(Outgoing::Reply(body, target)) => (
                ClientMessage::SendMessage {
                    channel_id: channel,
                    body: body.clone(),
                    reply_to: Some(target.message),
                },
                Purpose::Reply(SentReply {
                    body,
                    channel,
                    target,
                }),
            ),
            Some(Outgoing::Edit(message_id, body)) => (
                ClientMessage::EditMessage { message_id, body },
                Purpose::Edit,
            ),
        };
        let sending = matches!(purpose, Purpose::Send(_) | Purpose::Reply(_));
        let mut commands = vec![Command::Request {
            server,
            message,
            purpose,
        }];
        // Envoyer un message ramène au bas du fil (F214) ; le serveur
        // traite l'envoi avant la page des derniers messages, qui le
        // contient donc.
        if sending {
            commands.extend(self.return_to_latest(server, channel, states));
        }
        commands
    }

    /// Modifier un de ses messages du canal affiché (F33).
    pub(super) fn start_edit(&mut self, id: MessageId, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let own = state
            .messages(channel)
            .into_iter()
            .find(|message| message.id == id && message.author_id == state.user_id());
        if let Some(message) = own {
            self.composer
                .start_edit(id, message.body.as_str(), &mut self.revisions);
        }
        Vec::new()
    }

    /// Supprimer un message du canal affiché : le sien, ou n'importe lequel
    /// pour un admin (F33, F34).
    pub(super) fn delete_message(
        &mut self,
        id: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let allowed = state.messages(channel).into_iter().any(|message| {
            message.id == id
                && (message.author_id == state.user_id() || state.role() == Role::Admin)
        });
        if !allowed {
            return Vec::new();
        }
        vec![Command::Request {
            server,
            message: ClientMessage::DeleteMessage { message_id: id },
            purpose: Purpose::Delete,
        }]
    }

    /// Garde le texte analysé des messages chargés du canal affiché (F190
    /// à F194, F200) : appelé avant chaque écran publié, il n'analyse que
    /// les messages nouveaux ou modifiés, ou tous si le canal affiché ou
    /// son réglage de mise en forme a changé (F199, bascule à chaud). Les
    /// extraits de la liste des épinglés ouverte suivent (F218).
    pub(crate) fn sync_bodies(&mut self, states: &dyn ServerStates) {
        self.sync_pin_excerpts(states);
        self.sync_search_excerpts(states);
        let Some((server, channel)) = self.current() else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        let Some(info) = state.channels().iter().find(|info| info.id == channel) else {
            return;
        };
        let messages = state.messages(channel);
        self.bodies.sync(
            (server, channel, info.formatting),
            messages
                .iter()
                .map(|message| (message.id, message.body.as_str())),
        );
        self.bodies.quotes.sync(
            info.formatting,
            messages
                .iter()
                .filter_map(|message| super::replies::cited(message)),
        );
    }

    /// Bouton de la barre d'outils ou raccourci de la zone d'écriture,
    /// pendant l'écriture comme pendant la modification d'un message
    /// (F195, F196) ; sans effet dans un canal sans mise en forme (F200).
    pub(super) fn format(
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

    /// Réglage de mise en forme du canal affiché (F199).
    pub(super) fn current_formatting(
        &self,
        states: &dyn ServerStates,
    ) -> Option<ChannelFormatting> {
        let (server, channel) = self.current()?;
        let state = states.state(server)?;
        let info = state.channels().iter().find(|info| info.id == channel)?;
        Some(info.formatting)
    }

    /// Révèle un spoiler d'un message du canal affiché (F193).
    pub(super) fn reveal_spoiler(
        &mut self,
        id: MessageId,
        spoiler: usize,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.sync_bodies(states);
        self.bodies.reveal(id, spoiler);
        Vec::new()
    }

    /// Page d'historique non reçue : elle pourra être redemandée.
    fn history_failed(&mut self, server: ServerId, channel: ChannelId) {
        if let Some(slot) = self.slot_mut(server) {
            slot.loading.remove(&channel);
            slot.fetched.remove(&channel);
        }
    }

    /// Une requête a échoué : on l'explique, et le brouillon d'un message
    /// non envoyé est rendu.
    pub(crate) fn request_failed(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        error: &RequestError,
    ) {
        let failed: fn(String) -> ChatText = match purpose {
            Purpose::Share(why) => {
                // Refus du partage : passés par `request_answered`.
                tracing::debug!("requête du partage refusée ({why:?}) : {error}");
                return;
            }
            Purpose::Speaking => {
                tracing::debug!("début ou fin de parole non annoncé : {error}");
                return;
            }
            // Saut refusé : passé par `jump_refused`.
            Purpose::Jump(..) => return,
            // Épinglés : passés par `pins_refused`.
            Purpose::Pin(_) | Purpose::Pins(..) => return,
            // Recherche : passée par `search_refused`.
            Purpose::Search(_) => return,
            Purpose::Admin(action) => return self.admin_failed(action, error),
            Purpose::Token => return self.token_failed(error),
            Purpose::React => return self.reaction_failed(error),
            Purpose::Reactors(message, emoji) => {
                tracing::debug!("qui a réagi : demande refusée : {error}");
                return self.reactors_failed(server, message, emoji);
            }
            // Réponse : passée par `reply_failed`.
            Purpose::Reply(_) => return,
            Purpose::Send(body) => {
                self.composer.restore(&body, &mut self.revisions);
                ChatText::SendFailed
            }
            Purpose::Edit => ChatText::EditFailed,
            Purpose::Delete => ChatText::DeleteFailed,
            Purpose::History(channel) => {
                self.history_failed(server, channel);
                ChatText::HistoryFailed
            }
        };
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            failed(ConnectionText::Request(error.clone(), zone).text(lang)).text(lang)
        }));
    }
}

/// Demande la page d'historique antérieure au plus ancien message chargé,
/// ou les derniers messages s'il n'y en a aucun (F32).
fn fetch_older(server: ServerId, channel: ChannelId, state: &ServerState) -> Command {
    let anchor = HistoryAnchor::older_than(state.oldest_loaded(channel));
    fetch(server, channel, anchor)
}

/// Marque le canal lu jusqu'au dernier message chargé, s'il a des non-lus.
pub(super) fn mark_read(
    server: ServerId,
    channel: ChannelId,
    state: &ServerState,
) -> Option<Command> {
    if state.unread(channel) == 0 {
        return None;
    }
    let last = state.messages(channel).last()?.id;
    Some(Command::MarkRead {
        server,
        channel,
        message: last,
    })
}
