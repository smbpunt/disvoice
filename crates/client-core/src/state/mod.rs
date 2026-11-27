//! État local d'un serveur, tenu à jour à partir de `welcome` puis des
//! événements reçus : disposition, utilisateurs en ligne, messages et
//! non-lus. Logique pure, sans réseau.

mod chat;

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelId, ChannelInfo, ChatMessage, MessageId, OnlineUser, Role,
    ServerAccess, ServerMessage, ServerName, UserId,
};

use crate::connection::Welcome;
use crate::requests::HistoryPage;
use chat::ChannelChat;

/// Ce que le client sait d'un serveur auquel il est connecté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    me: UserId,
    role: Role,
    name: ServerName,
    access: ServerAccess,
    default_bitrate: Bitrate,
    categories: Vec<CategoryInfo>,
    channels: Vec<ChannelInfo>,
    users: Vec<OnlineUser>,
    chats: HashMap<ChannelId, ChannelChat>,
}

impl ServerState {
    /// État initial, tiré de l'accueil du serveur.
    pub fn from_welcome(welcome: &Welcome) -> Self {
        let server = &welcome.server;
        let chats = server
            .unread
            .iter()
            .map(|unread| (unread.channel_id, ChannelChat::with_unread(unread.count)))
            .collect();
        Self {
            me: welcome.user_id,
            role: welcome.role,
            name: server.name.clone(),
            access: server.access,
            default_bitrate: server.default_bitrate,
            categories: server.categories.clone(),
            channels: server.channels.clone(),
            users: server.users.clone(),
            chats,
        }
    }

    /// Met l'état à jour avec un message du serveur.
    pub fn apply(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::UserConnected { user } => {
                self.users.retain(|known| known.user_id != user.user_id);
                self.users.push(user.clone());
                self.users.sort_by_key(|known| known.user_id);
            }
            ServerMessage::UserDisconnected { user_id } => {
                self.users.retain(|known| known.user_id != *user_id);
            }
            ServerMessage::RoleChanged { user_id, role } => self.role_changed(*user_id, *role),
            ServerMessage::ServerRenamed { name } => self.name = name.clone(),
            ServerMessage::ServerAccessChanged { access } => self.access = *access,
            ServerMessage::LayoutChanged {
                categories,
                channels,
            } => self.layout_changed(categories, channels),
            ServerMessage::MessageCreated { message } => {
                let me = self.me;
                self.chat_mut(message.channel_id)
                    .created(message.clone(), me);
            }
            ServerMessage::MessageEdited { message } => {
                self.chat_mut(message.channel_id).edited(message.clone());
            }
            ServerMessage::MessageDeleted {
                channel_id,
                message_id,
            } => self.chat_mut(*channel_id).deleted(*message_id),
            ServerMessage::History {
                channel_id,
                messages,
                state,
            } => self.chat_mut(*channel_id).add_page(messages, *state),
            // Connexion et réponses : traitées par `Connection`.
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. } => {}
            // Vocal : présence et session WebRTC relèvent du transport vocal.
            ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::SpeakingChanged { .. } => {}
        }
    }

    /// Ajoute une page d'historique reçue par `Connection::fetch_history`.
    pub fn add_history(&mut self, channel_id: ChannelId, page: &HistoryPage) {
        self.chat_mut(channel_id)
            .add_page(&page.messages, page.state);
    }

    /// Note localement la lecture jusqu'à `message_id` (à envoyer aussi au
    /// serveur par `Connection::mark_read`).
    pub fn mark_read(&mut self, channel_id: ChannelId, message_id: MessageId) {
        self.chat_mut(channel_id).mark_read(message_id);
    }

    /// Identifiant de l'utilisateur connecté.
    pub fn user_id(&self) -> UserId {
        self.me
    }

    /// Rôle de l'utilisateur connecté.
    pub fn role(&self) -> Role {
        self.role
    }

    /// Nom du serveur.
    pub fn name(&self) -> &ServerName {
        &self.name
    }

    /// Public ou protégé par mot de passe.
    pub fn access(&self) -> ServerAccess {
        self.access
    }

    /// Débit des nouveaux canaux vocaux.
    pub fn default_bitrate(&self) -> Bitrate {
        self.default_bitrate
    }

    /// Catégories, dans l'ordre d'affichage.
    pub fn categories(&self) -> &[CategoryInfo] {
        &self.categories
    }

    /// Canaux, hors catégorie d'abord puis par catégorie et position.
    pub fn channels(&self) -> &[ChannelInfo] {
        &self.channels
    }

    /// Utilisateurs en ligne, par identifiant.
    pub fn users(&self) -> &[OnlineUser] {
        &self.users
    }

    /// Messages chargés d'un canal, du plus ancien au plus récent.
    pub fn messages(&self, channel_id: ChannelId) -> Vec<&ChatMessage> {
        self.chats
            .get(&channel_id)
            .map(|chat| chat.messages().collect())
            .unwrap_or_default()
    }

    /// Plus ancien message chargé : le `before` de la page d'historique suivante.
    pub fn oldest_loaded(&self, channel_id: ChannelId) -> Option<MessageId> {
        self.chats.get(&channel_id).and_then(ChannelChat::oldest)
    }

    /// Tout l'historique du canal est-il chargé ?
    pub fn history_complete(&self, channel_id: ChannelId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(ChannelChat::is_complete)
    }

    /// Non-lus d'un canal (F35).
    pub fn unread(&self, channel_id: ChannelId) -> u64 {
        self.chats.get(&channel_id).map_or(0, ChannelChat::unread)
    }

    /// Non-lus de tout le serveur (F35).
    pub fn total_unread(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread).sum()
    }

    fn chat_mut(&mut self, channel_id: ChannelId) -> &mut ChannelChat {
        self.chats.entry(channel_id).or_default()
    }

    fn role_changed(&mut self, user_id: UserId, role: Role) {
        if user_id == self.me {
            self.role = role;
        }
        if let Some(user) = self.users.iter_mut().find(|user| user.user_id == user_id) {
            user.role = role;
        }
    }

    fn layout_changed(&mut self, categories: &[CategoryInfo], channels: &[ChannelInfo]) {
        self.categories = categories.to_vec();
        self.channels = channels.to_vec();
        // Un canal supprimé emporte son historique et ses non-lus.
        self.chats
            .retain(|id, _| channels.iter().any(|channel| channel.id == *id));
    }
}

#[cfg(test)]
mod tests;
