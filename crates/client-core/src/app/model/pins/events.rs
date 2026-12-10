//! Événements des serveurs qui touchent les épinglés (F218, F219) : la
//! liste ouverte suit épinglages, désépinglages, suppressions et
//! modifications, et elle est redemandée quand ce que le lecteur peut lire
//! change (reconnexion, vue rafraîchie, réglage d'historique du canal).
//! Une page qui n'est plus attendue, pour un autre canal ou une liste
//! fermée, est ignorée.

use disvoice_protocol::{ChannelId, ChatMessage, MessageId, ServerMessage};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use crate::servers::{ServerEvent, ServerEventKind, ServerId};
use crate::state::{Pinned, WindowPlace};

impl AppModel {
    /// Événement d'un serveur, après le reste du modèle (le fil suit déjà
    /// le chat affiché). Une connexion perdue n'aura pas les pages qu'elle
    /// attendait ; synchronisée, elle redemande la liste ouverte.
    pub(in super::super) fn pins_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let server = event.server;
        match &event.kind {
            // `Connected` suit la synchronisation : la liste redemandée
            // alors est en route, elle n'est pas oubliée.
            ServerEventKind::Status(status) => {
                if status.without_session() {
                    self.side.pins.requests.remove(&server);
                }
                Vec::new()
            }
            ServerEventKind::Synchronized => {
                self.side.pins.requests.remove(&server);
                self.reload_pins(server, states)
            }
            ServerEventKind::Message(message) => self.pin_message(server, message, states),
            ServerEventKind::Voice(_) => Vec::new(),
        }
    }

    /// Message d'un serveur : chaque message qui touche les épinglés a sa
    /// fonction ; les autres ne les touchent pas.
    fn pin_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        use ServerMessage as M;
        match message {
            M::MessagePinned {
                channel_id: c,
                message_id: m,
            } => self.message_pinned(server, *c, *m, states),
            M::MessageUnpinned {
                channel_id: c,
                message_id: m,
            } => self.unpinned(server, *c, *m),
            M::MessageDeleted {
                channel_id: c,
                message_id: m,
            } => self.deleted(server, *c, *m),
            M::MessageEdited { message } => self.edited(server, message),
            M::Pins {
                channel_id,
                messages,
                state,
            } => self.page_arrived(server, *channel_id, (messages, *state)),
            M::ViewRefreshed { .. } => self.reload_pins(server, states),
            M::LayoutChanged { .. } => self.history_mode_changed(server, states),
            M::Hello { .. } | M::Welcome { .. } | M::Ack { .. } | M::Error { .. } => Vec::new(),
            M::Disconnected { .. } | M::UserConnected { .. } => Vec::new(),
            M::UserDisconnected { .. } | M::RoleChanged { .. } => Vec::new(),
            M::ServerRenamed { .. } | M::ServerAccessChanged { .. } => Vec::new(),
            M::DefaultBitrateChanged { .. } | M::VoiceJoined { .. } => Vec::new(),
            M::VoiceLeft { .. } | M::SelfVoiceChanged { .. } | M::SdpOffer { .. } => Vec::new(),
            M::SdpAnswer { .. } | M::IceCandidate { .. } | M::VoiceTrack { .. } => Vec::new(),
            M::SpeakingChanged { .. } | M::ServerMuteChanged { .. } => Vec::new(),
            M::VoiceMoved { .. } | M::ShareStarted { .. } | M::ShareStopped { .. } => Vec::new(),
            M::ShareBitrateChanged { .. } | M::History { .. } | M::Reactors { .. } => Vec::new(),
            M::ReactionChanged { .. } | M::ReactionCleared { .. } => Vec::new(),
            M::SearchResults { .. } | M::Config { .. } => Vec::new(),
            M::ConfigPlan { .. } | M::ConfigApplied { .. } => Vec::new(),
            // Un message nouveau n'est jamais épinglé : il l'est ensuite,
            // par `message_pinned`.
            M::MessageCreated { .. } => Vec::new(),
        }
    }

    /// Un admin a épinglé un message (F219). Dans le fil affiché aux
    /// derniers messages, une ligne le dit sous le plus récent ; dans la
    /// liste ouverte, il entre s'il est chargé, sinon la liste est
    /// redemandée, comme quand sa première page n'est pas encore arrivée
    /// (elle a pu être lue avant lui). Annoncé après sa suppression
    /// (limite connue du protocole), il est ignoré.
    fn message_pinned(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        id: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let place = (server, channel);
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if self.side.pins.notices.is_gone(place, id) {
            return Vec::new();
        }
        let latest = state.window_place(channel) == WindowPlace::Latest;
        if self.thread.channel() == Some(place)
            && latest
            && let Some(last) = state.newest_loaded(channel)
        {
            self.side.pins.notices.pinned(place, last);
        }
        let known = state.loaded_message(channel, id);
        let outdated = self
            .pin_list(server, channel)
            .is_some_and(|list| !list.loaded() || list.pinned(id, known) == Pinned::Reload);
        if outdated {
            self.pins_outdated(server, channel)
        } else {
            Vec::new()
        }
    }

    /// Désépinglé : il sort de la liste ; avant sa première page, elle est
    /// redemandée, et vidée alors qu'il en reste, aussi.
    fn unpinned(&mut self, server: ServerId, channel: ChannelId, id: MessageId) -> Vec<Command> {
        let outdated = self.pin_list(server, channel).is_some_and(|list| {
            list.removed(id);
            !list.loaded()
        });
        if outdated {
            return self.pins_outdated(server, channel);
        }
        self.pins_settled(server, channel)
    }

    /// Supprimé : il sort de la liste, et un épinglage annoncé après est
    /// ignoré dans le fil affiché.
    fn deleted(&mut self, server: ServerId, channel: ChannelId, id: MessageId) -> Vec<Command> {
        if self.thread.channel() == Some((server, channel)) {
            self.side.pins.notices.deleted((server, channel), id);
        }
        if let Some(list) = self.pin_list(server, channel) {
            list.removed(id);
        }
        self.pins_settled(server, channel)
    }

    /// Modifié : son extrait suit ; désépinglé entre-temps, il sort.
    fn edited(&mut self, server: ServerId, message: &ChatMessage) -> Vec<Command> {
        let channel = message.channel_id;
        if let Some(list) = self.pin_list(server, channel) {
            list.edited(message);
        }
        self.pins_settled(server, channel)
    }
}
