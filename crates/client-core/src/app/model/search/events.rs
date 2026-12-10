//! Événements des serveurs qui touchent la recherche (F222, F224) : les
//! résultats ouverts suivent suppressions et modifications ; ils sont
//! redemandés quand ce que le lecteur peut lire a pu changer (canal perdu,
//! réglage d'historique changé, vue rafraîchie, reconnexion). Le client
//! ne trie jamais lui-même ce qu'il a le droit de lire : il relance la
//! recherche et montre ce que le serveur rend.

use disvoice_protocol::{ChatMessage, MessageId, SearchScope, ServerMessage};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::side::Side;
use super::layout;
use crate::servers::{ServerEvent, ServerEventKind, ServerId};
use crate::state::search::SearchList;

impl AppModel {
    /// Événement d'un serveur, après le reste du modèle (l'état du serveur
    /// est déjà à jour). Une connexion perdue n'aura pas les pages qu'elle
    /// attendait ; synchronisée, elle relance la recherche ouverte.
    pub(in super::super) fn search_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let server = event.server;
        match &event.kind {
            // `Connected` suit la synchronisation : la relance faite alors
            // est en route, elle n'est pas oubliée.
            ServerEventKind::Status(status) if status.without_session() => {
                self.results_lost(server)
            }
            ServerEventKind::Status(_) => Vec::new(),
            ServerEventKind::Synchronized => self.relaunch_search(server, states),
            ServerEventKind::Message(message) => self.search_message(server, message, states),
            ServerEventKind::Voice(_) => Vec::new(),
        }
    }

    /// Message d'un serveur : chaque message qui touche la recherche a sa
    /// fonction ; les autres ne la touchent pas.
    fn search_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        use ServerMessage as M;
        match message {
            M::SearchResults { messages, state } => {
                self.results_arrived(server, (messages, *state))
            }
            M::MessageDeleted { message_id, .. } => {
                self.result_deleted(server, *message_id);
                Vec::new()
            }
            M::MessageEdited { message } => {
                self.result_edited(server, message);
                Vec::new()
            }
            M::LayoutChanged { .. } => self.layout_moved(server, states),
            M::ViewRefreshed { .. } => self.relaunch_search(server, states),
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
            M::MessagePinned { .. } | M::MessageUnpinned { .. } | M::Pins { .. } => Vec::new(),
            M::Config { .. } | M::ConfigPlan { .. } | M::ConfigApplied { .. } => Vec::new(),
            // Un message nouveau n'entre pas dans des résultats déjà
            // affichés : une nouvelle recherche le trouvera.
            M::MessageCreated { .. } => Vec::new(),
        }
    }

    /// Supprimé : il disparaît des résultats affichés (F224).
    fn result_deleted(&mut self, server: ServerId, id: MessageId) {
        if let Some(running) = self.running_on(server) {
            running.list.removed(id);
        }
    }

    /// Modifié : le résultat montre le nouveau texte s'il correspond
    /// encore, et disparaît sinon (F224).
    fn result_edited(&mut self, server: ServerId, message: &ChatMessage) {
        if let Some(running) = self.running_on(server) {
            running.list.edited(message, &running.words);
        }
    }

    /// Nouvelle disposition : un canal perdu, ou dont le réglage
    /// d'historique a changé (F53), peut avoir des résultats que je ne
    /// peux plus lire (F224). La recherche est alors relancée : le serveur
    /// seul dit ce qui est lisible.
    fn layout_moved(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let now = states.state(server).map(layout).unwrap_or_default();
        match self.running_on(server) {
            Some(running) if running.layout != now => self.relaunch_search(server, states),
            Some(_) | None => Vec::new(),
        }
    }

    /// Ce que la session peut lire a pu changer (reconnexion, vue
    /// rafraîchie, disposition) : la recherche ouverte sur ce serveur
    /// repart de sa première page, et ses anciens résultats sont retirés.
    /// Une page encore en route pour elle sera ignorée. Cherchée dans un
    /// canal qui n'est plus du tout dans ma disposition, elle ne peut plus
    /// être demandée : les résultats se ferment.
    fn relaunch_search(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let search = self.side.search.searches + 1;
        let state = states.state(server);
        let Some(scope) = self.running_on(server).map(|running| running.scope) else {
            return Vec::new();
        };
        let gone = match scope {
            SearchScope::Channel { channel_id } => {
                state.is_some_and(|state| state.channel(channel_id).is_none())
            }
            SearchScope::Server => false,
        };
        if gone {
            self.show_side(Side::Members);
            return Vec::new();
        }
        let Some(running) = self.running_on(server) else {
            return Vec::new();
        };
        running.search = search;
        running.layout = state.map(layout).unwrap_or_default();
        running.list = SearchList::default();
        self.side.search.searches = search;
        self.side.search.requests.drop_queued();
        self.request_results(None)
    }
}
