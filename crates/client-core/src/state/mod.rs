//! État local d'un serveur, tenu à jour à partir de `welcome` puis des
//! événements reçus : disposition, utilisateurs en ligne, messages,
//! non-lus et mentions (F152), présence vocale, coupures, état
//! micro/casque (F140) et partages annoncés.
//! Logique pure, sans réseau.

mod chat;
mod voice;

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChatMessage,
    HistoryMode, MessageId, OnlineUser, Role, SelfVoice, ServerAccess, ServerMessage, ServerName,
    ServerSnapshot, ShareInfo, SharePolicy, UserId, VideoBitrate,
};

use crate::connection::Welcome;
use crate::requests::HistoryPage;
use chat::ChannelChat;
use voice::VoicePresence;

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
    voice: VoicePresence,
    shares: Vec<ShareInfo>,
    share_max_bitrate: VideoBitrate,
}

impl ServerState {
    /// État initial, tiré de l'accueil du serveur.
    pub fn from_welcome(welcome: &Welcome) -> Self {
        Self::from_snapshot(welcome.user_id, welcome.role, &welcome.server)
    }

    fn from_snapshot(me: UserId, role: Role, server: &ServerSnapshot) -> Self {
        let chats = server
            .unread
            .iter()
            .map(|unread| {
                let chat = ChannelChat::with_unread(unread);
                (unread.channel_id, chat)
            })
            .collect();
        Self {
            me,
            role,
            name: server.name.clone(),
            access: server.access,
            default_bitrate: server.default_bitrate,
            categories: server.categories.clone(),
            channels: server.channels.clone(),
            users: server.users.clone(),
            chats,
            voice: VoicePresence::new(&server.voice_states),
            shares: server.shares.clone(),
            share_max_bitrate: server.share_max_bitrate,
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
            ServerMessage::UserDisconnected { user_id } => self.user_left(*user_id),
            ServerMessage::RoleChanged { user_id, role } => self.role_changed(*user_id, *role),
            ServerMessage::ServerRenamed { name } => self.name = name.clone(),
            ServerMessage::ServerAccessChanged { access } => self.access = *access,
            ServerMessage::DefaultBitrateChanged { bitrate } => self.default_bitrate = *bitrate,
            ServerMessage::ViewRefreshed { server } => self.view_refreshed(server),
            ServerMessage::LayoutChanged {
                categories,
                channels,
            } => self.layout_changed(categories, channels),
            ServerMessage::MessageCreated { message } => self.message_created(message),
            ServerMessage::MessageEdited { message } => {
                let me = self.me;
                self.chat_mut(message.channel_id)
                    .edited(message.clone(), me);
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
            | ServerMessage::Disconnected { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. } => {}
            // La raison (F136) ne change pas la présence (sons : T37).
            ServerMessage::VoiceJoined {
                user_id,
                channel_id,
                server_mute,
                self_voice,
                ..
            } => self
                .voice
                .joined(*user_id, *channel_id, *server_mute, *self_voice),
            ServerMessage::SelfVoiceChanged { user_id, state, .. } => {
                self.voice.self_voice_changed(*user_id, *state);
            }
            ServerMessage::ServerMuteChanged { user_id, state } => {
                self.voice.mute_changed(*user_id, *state);
            }
            ServerMessage::ShareStarted { share } => {
                self.shares.retain(|known| known.user_id != share.user_id);
                self.shares.push(*share);
            }
            ServerMessage::ShareStopped { user_id, .. } => {
                self.shares.retain(|share| share.user_id != *user_id);
            }
            ServerMessage::ShareBitrateChanged { max_bitrate } => {
                self.share_max_bitrate = *max_bitrate;
            }
            // Signal au transport vocal : la présence suit par
            // `voice_left` et `voice_joined`.
            ServerMessage::VoiceMoved { .. } => {}
            ServerMessage::VoiceLeft { user_id, .. } => self.voice.left(*user_id),
            ServerMessage::SpeakingChanged { user_id, state, .. } => {
                self.voice.speaking_changed(*user_id, *state);
            }
            // Session WebRTC : traitée par `VoiceSession`.
            ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. } => {}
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

    /// Non-lus d'un canal qui mentionnent l'utilisateur, `@tous` compris
    /// (F115) : le total des pastilles (F152).
    pub fn unread_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::unread_mentions)
    }

    /// Non-lus du serveur qui le mentionnent, `@tous` compris (F115).
    pub fn total_unread_mentions(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread_mentions).sum()
    }

    /// Non-lus d'un canal qui le mentionnent par `@pseudo` (F152).
    pub fn unread_personal_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::personal_mentions)
    }

    /// Non-lus d'un canal qui portent `@tous` (F152).
    pub fn unread_everyone_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::everyone_mentions)
    }

    /// Droit de partager d'un canal vocal (F119) ; `None` pour un canal
    /// texte ou inconnu.
    pub fn channel_share(&self, channel_id: ChannelId) -> Option<SharePolicy> {
        match self.channel(channel_id)?.kind {
            ChannelKind::Voice { share, .. } => Some(share),
            ChannelKind::Text => None,
        }
    }

    /// Micro de cet utilisateur coupé par un admin (F109) ?
    pub fn is_server_muted(&self, user_id: UserId) -> bool {
        self.voice.is_muted(user_id)
    }

    /// Micro et casque choisis en vocal (F140) ; `None` hors du vocal.
    pub fn self_voice(&self, user_id: UserId) -> Option<SelfVoice> {
        self.voice.self_voice(user_id)
    }

    /// Partages d'écran en cours, dans l'ordre de leur annonce (F120).
    pub fn shares(&self) -> &[ShareInfo] {
        &self.shares
    }

    /// Plafond de débit d'un partage d'écran (F125).
    pub fn share_max_bitrate(&self) -> VideoBitrate {
        self.share_max_bitrate
    }

    /// Historique d'un canal (F53) ; `None` pour un canal inconnu.
    pub fn channel_history(&self, channel_id: ChannelId) -> Option<HistoryMode> {
        self.channel(channel_id).map(|channel| channel.history)
    }

    /// Accès d'un canal (F73) ; `None` pour un canal inconnu.
    pub fn channel_audience(&self, channel_id: ChannelId) -> Option<ChannelAudience> {
        self.channel(channel_id).map(|channel| channel.audience)
    }

    fn channel(&self, channel_id: ChannelId) -> Option<&ChannelInfo> {
        self.channels
            .iter()
            .find(|channel| channel.id == channel_id)
    }

    /// Débit d'un canal vocal ; `None` pour un canal texte ou inconnu.
    pub fn channel_bitrate(&self, channel_id: ChannelId) -> Option<Bitrate> {
        let channel = self
            .channels
            .iter()
            .find(|channel| channel.id == channel_id)?;
        match channel.kind {
            ChannelKind::Voice { bitrate, .. } => Some(bitrate),
            ChannelKind::Text => None,
        }
    }

    /// Canal vocal d'un utilisateur (F12).
    pub fn voice_channel_of(&self, user_id: UserId) -> Option<ChannelId> {
        self.voice.channel_of(user_id)
    }

    /// Canal vocal où l'on se trouve soi-même.
    pub fn active_voice_channel(&self) -> Option<ChannelId> {
        self.voice.channel_of(self.me)
    }

    /// Débit du canal vocal actif, sur lequel régler l'encodeur (F26).
    pub fn active_bitrate(&self) -> Option<Bitrate> {
        self.channel_bitrate(self.active_voice_channel()?)
    }

    /// Participants d'un canal vocal, par identifiant croissant (F12).
    pub fn voice_participants(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.voice.participants(channel_id)
    }

    /// Cet utilisateur parle-t-il (F25) ?
    pub fn is_speaking(&self, user_id: UserId) -> bool {
        self.voice.is_speaking(user_id)
    }

    fn chat_mut(&mut self, channel_id: ChannelId) -> &mut ChannelChat {
        self.chats.entry(channel_id).or_default()
    }

    fn user_left(&mut self, user_id: UserId) {
        self.users.retain(|known| known.user_id != user_id);
        self.voice.left(user_id);
        self.shares.retain(|share| share.user_id != user_id);
    }

    fn message_created(&mut self, message: &ChatMessage) {
        let me = self.me;
        self.chat_mut(message.channel_id)
            .created(message.clone(), me);
    }

    fn role_changed(&mut self, user_id: UserId, role: Role) {
        if user_id == self.me {
            self.role = role;
        }
        if let Some(user) = self.users.iter_mut().find(|user| user.user_id == user_id) {
            user.role = role;
        }
    }

    /// Ce que la session voit a changé : l'état est remplacé, non-lus et
    /// présences compris. Le rôle est celui que la liste des utilisateurs
    /// donne pour soi.
    fn view_refreshed(&mut self, server: &ServerSnapshot) {
        let role = server
            .users
            .iter()
            .find(|user| user.user_id == self.me)
            .map_or(self.role, |user| user.role);
        *self = Self::from_snapshot(self.me, role, server);
    }

    fn layout_changed(&mut self, categories: &[CategoryInfo], channels: &[ChannelInfo]) {
        self.categories = categories.to_vec();
        self.channels = channels.to_vec();
        // Un canal supprimé emporte son historique et ses non-lus.
        self.chats
            .retain(|id, _| channels.iter().any(|channel| channel.id == *id));
        // Les participants d'un canal supprimé le quittent, ses partages
        // avec eux.
        self.voice.layout_changed(channels);
        self.shares.retain(|share| {
            channels
                .iter()
                .any(|channel| channel.id == share.channel_id)
        });
    }
}

#[cfg(test)]
mod tests;
