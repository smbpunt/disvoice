//! Événements des serveurs : état des connexions, synchronisation et
//! messages en temps réel (F35).

use disvoice_protocol::ServerMessage;

use super::super::command::Command;
use super::super::states::ServerStates;
use super::chat::mark_read;
use super::{AppModel, Slot};
use crate::servers::{ConnectionStatus, ServerEvent, ServerEventKind, ServerId};

impl AppModel {
    /// Applique un événement de serveur, déjà appliqué à son état par le
    /// gestionnaire.
    pub(crate) fn handle_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let shown = self.current();
        let commands = self.apply_event(event, states);
        self.shown_changed(shown);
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
                Vec::new()
            }
            ServerEventKind::Synchronized => self.synchronized(server, states),
            ServerEventKind::Message(message) => self.server_message(server, message, states),
            // Le vocal s'affichera avec T5 ; la présence passe par `Message`.
            ServerEventKind::Voice(_) => Vec::new(),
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
                self.mark_current_read(server, message.channel_id, states)
            }
            ServerMessage::MessageDeleted { message_id, .. } => {
                if self.selected == Some(server)
                    && self.composer.editing() == Some(*message_id)
                    && self.composer.cancel_edit(&mut self.revisions)
                {
                    self.notice = Some("Le message en cours de modification a été supprimé".into());
                }
                Vec::new()
            }
            ServerMessage::LayoutChanged { .. } => {
                self.ensure_channel(server, states);
                if self.selected == Some(server) {
                    self.refresh_current(states)
                } else {
                    Vec::new()
                }
            }
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::RoleChanged { .. }
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. } => Vec::new(),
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
