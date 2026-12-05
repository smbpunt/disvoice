//! Événements des serveurs : état des connexions, synchronisation et
//! messages en temps réel (F35).

use disvoice_protocol::{MessageId, Role, ServerMessage, UserId};

use super::super::command::Command;
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::chat::mark_read;
use super::voice::{VoiceMove, presence_cue};
use super::{AppModel, Slot};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;

impl AppModel {
    /// Applique un événement de serveur, déjà appliqué à son état par le
    /// gestionnaire.
    pub(crate) fn handle_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let shown = self.current();
        let mut commands = self.apply_event(event, states);
        self.shown_changed(shown);
        commands.extend(self.share_reconcile(states));
        commands
    }

    fn apply_event(&mut self, event: &ServerEvent, states: &dyn ServerStates) -> Vec<Command> {
        let server = event.server;
        if self.form_server() == Some(server) {
            return self.form_event(server, &event.kind, states);
        }
        if self.slot(server).is_none() {
            return Vec::new();
        }
        match &event.kind {
            ServerEventKind::Status(status) => {
                self.status_changed(server, status);
                if matches!(status, ConnectionStatus::Stopped(_)) {
                    self.voice_links.remove(&server);
                }
                Vec::new()
            }
            ServerEventKind::Synchronized => self.synchronized(server, states),
            ServerEventKind::Message(message) => self.server_message(server, message, states),
            ServerEventKind::Voice(status) => self.voice_changed(server, status, states),
        }
    }

    /// Connexion (ou reconnexion) établie : l'état vient d'être reconstruit,
    /// l'historique du canal affiché est à recharger.
    fn synchronized(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.status = ConnectionStatus::Connected;
            slot.fetched.clear();
            slot.loading.clear();
        }
        self.modals.forget(server);
        self.ensure_channel(server, states);
        if self.selected == Some(server) {
            self.refresh_current(states)
        } else {
            Vec::new()
        }
    }

    fn server_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match message {
            ServerMessage::History { channel_id, .. } => {
                if let Some(slot) = self.slot_mut(server) {
                    slot.loading.remove(channel_id);
                }
                self.mark_current_read(server, *channel_id, states)
            }
            ServerMessage::MessageCreated { message } => {
                let cue = states
                    .state(server)
                    .and_then(|state| self.mention_cue(state, message));
                let mut commands = self.mark_current_read(server, message.channel_id, states);
                commands.extend(cue);
                commands
            }
            ServerMessage::MessageDeleted { message_id, .. } => {
                self.message_deleted(server, *message_id);
                Vec::new()
            }
            ServerMessage::LayoutChanged { .. } | ServerMessage::ViewRefreshed { .. } => {
                self.layout_changed(server, states)
            }
            ServerMessage::RoleChanged { user_id, role } => {
                self.role_changed(server, *user_id, *role, states);
                Vec::new()
            }
            ServerMessage::UserDisconnected { user_id } => {
                self.user_left(server, *user_id);
                Vec::new()
            }
            ServerMessage::VoiceJoined {
                user_id,
                channel_id,
                ..
            } => {
                let movement = VoiceMove::Arrived {
                    user: *user_id,
                    channel: *channel_id,
                };
                presence_cue(server, movement, states)
            }
            // La raison (F136) sert aux sons et au bandeau de T37.
            ServerMessage::VoiceLeft {
                user_id,
                channel_id,
                ..
            } => {
                let movement = VoiceMove::Departed {
                    user: *user_id,
                    channel: *channel_id,
                };
                presence_cue(server, movement, states)
            }
            ServerMessage::ServerMuteChanged { user_id, state } => {
                self.server_mute_changed(server, *user_id, *state, states);
                Vec::new()
            }
            ServerMessage::VoiceMoved { channel_id } => {
                self.voice_moved(server, *channel_id, states);
                Vec::new()
            }
            ServerMessage::ShareStopped {
                user_id, reason, ..
            } => self.share_stopped(server, *user_id, *reason, states),
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::DefaultBitrateChanged { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::SpeakingChanged { .. }
            // Suivi par l'état du serveur, sans rien afficher (T38).
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            // Suivis par l'état du serveur ; la chaîne de partage lit le
            // plafond elle-même.
            | ServerMessage::ShareStarted { .. }
            | ServerMessage::ShareBitrateChanged { .. } => Vec::new(),
        }
    }

    /// Le message en cours de modification a été supprimé.
    fn message_deleted(&mut self, server: ServerId, message: MessageId) {
        if self.selected == Some(server)
            && self.composer.editing() == Some(message)
            && self.composer.cancel_edit(&mut self.revisions)
        {
            self.notice = Some("Le message en cours de modification a été supprimé".into());
        }
    }

    /// Nouvelle disposition : le canal affiché peut avoir disparu.
    fn layout_changed(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        self.ensure_channel(server, states);
        if self.selected == Some(server) {
            self.refresh_current(states)
        } else {
            Vec::new()
        }
    }

    /// Un rôle change : le nôtre fait apparaître ou disparaître le menu
    /// d'administration.
    fn role_changed(
        &mut self,
        server: ServerId,
        user: UserId,
        role: Role,
        states: &dyn ServerStates,
    ) {
        let me = states.state(server).map(ServerState::user_id);
        if me == Some(user) {
            self.own_role_changed(server, role);
        }
    }

    /// Un utilisateur se déconnecte : sa fiche se ferme.
    fn user_left(&mut self, server: ServerId, user: UserId) {
        if let Some(Panel::User(card)) = &self.panel
            && card.server == server
            && card.user == user
        {
            self.close_panel();
        }
    }

    /// Le canal affiché reçoit des messages : ils sont lus (F35).
    fn mark_current_read(
        &self,
        server: ServerId,
        channel: disvoice_protocol::ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let shown = self.current() == Some((server, channel))
            && self.slot(server).is_some_and(Slot::is_online);
        match states.state(server) {
            Some(state) if shown => mark_read(server, channel, state).into_iter().collect(),
            Some(_) | None => Vec::new(),
        }
    }
}
