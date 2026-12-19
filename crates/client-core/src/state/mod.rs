//! Local state of a server, kept up to date from `welcome` then from the
//! events received: layout, online users, messages,
//! unread messages and mentions (F152), voice presence, cuts, microphone/headset
//! state (F140) and announced shares.
//! Pure logic, no network.

mod chat;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod draft_files;
mod layout;
mod near;
mod nicknames;
#[cfg(feature = "share")]
mod pins;
mod profile;
mod reactions;
#[cfg(feature = "share")]
pub(crate) mod search;
pub(crate) mod shown;
mod unread;
mod voice;
mod window;

use std::collections::HashMap;

use disvoice_protocol::{
    Bitrate, CategoryInfo, ChannelAudience, ChannelId, ChannelInfo, ChannelKind, ChatMessage,
    FileLimits, GifLibraryState, HistoryMode, MemberCount, MessageId, Nickname, OnlineUser,
    ProfileFeatures, Role, SelfVoice, ServerAccess, ServerMessage, ServerName, ServerSnapshot,
    ShareInfo, SharePolicy, StorageAlert, UserId, VideoBitrate,
};

use crate::connection::Welcome;
use crate::requests::HistoryPage;
use chat::ChannelChat;
use nicknames::Renamed;
#[cfg(feature = "share")]
pub(crate) use pins::{PinAnswer, PinCursor, PinList, PinRefusal, PinRequests, Pinned};
use voice::VoicePresence;
#[cfg(feature = "share")]
pub(crate) use {reactions::Chip, window::WindowPlace};

/// What the client knows about a server it is connected to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    me: UserId,
    /// My nickname on this server, the server's (F279).
    nickname: Nickname,
    /// Members renamed during the session (F280).
    renamed: Renamed,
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
    file_limits: FileLimits,
    gif_library: GifLibraryState,
    storage_alert: StorageAlert,
    profile_features: ProfileFeatures,
    /// Identities ever connected, bans included (F314).
    member_count: MemberCount,
}

impl ServerState {
    /// Initial state, taken from the server's welcome.
    pub fn from_welcome(welcome: &Welcome) -> Self {
        let me = (welcome.user_id, welcome.nickname.clone());
        Self::from_snapshot(me, welcome.role, &welcome.server)
    }

    fn from_snapshot(
        (me, nickname): (UserId, Nickname),
        role: Role,
        server: &ServerSnapshot,
    ) -> Self {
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
            nickname,
            renamed: Renamed::default(),
            role,
            name: server.name.clone(),
            access: server.access,
            default_bitrate: server.default_bitrate,
            categories: server.categories.clone(),
            channels: server.channels.clone(),
            users: near::by_id(&server.users),
            chats,
            voice: VoicePresence::new(&server.voice_states),
            shares: server.shares.clone(),
            share_max_bitrate: server.share_max_bitrate,
            file_limits: server.file_limits,
            gif_library: server.gif_library,
            storage_alert: server.storage_alert,
            profile_features: server.profile_features,
            member_count: server.member_count,
        }
    }

    /// Updates the state with a server message.
    pub fn apply(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::UserConnected { user } => self.user_connected(user),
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
            ServerMessage::MessageEdited { message } => self.message_edited(message),
            ServerMessage::MessageDeleted {
                channel_id,
                message_id,
            } => self.chat_mut(*channel_id).deleted(*message_id),
            // Taken only if it is the expected page (F214).
            ServerMessage::History {
                channel_id,
                messages,
                older,
                newer,
                ..
            } => self.history_page(*channel_id, messages, (*older, *newer)),
            // Connection and responses: handled by `Connection`.
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. } => {}
            // Protocol 8 (profile): `profile.rs`.
            ServerMessage::Profile(event) => self.profile_event(event),
            ServerMessage::StorageAlert { alert } => self.storage_alert = *alert,
            ServerMessage::HistoryReset { channel_id } => self.chat_mut(*channel_id).reset_window(),
            // The reason (F136) does not change the presence (sounds: T37).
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
            ServerMessage::FileLimitsChanged { limits } => self.file_limits = *limits,
            ServerMessage::GifLibraryChanged { state } => self.gif_library = *state,
            ServerMessage::ShareBitrateChanged { max_bitrate } => {
                self.share_max_bitrate = *max_bitrate;
            }
            // Signal to the voice transport: the presence follows through
            // `voice_left` and `voice_joined`.
            ServerMessage::VoiceMoved { .. } => {}
            ServerMessage::VoiceLeft { user_id, .. } => self.voice.left(*user_id),
            ServerMessage::SpeakingChanged { user_id, state, .. } => {
                self.voice.speaking_changed(*user_id, *state);
            }
            // WebRTC session: handled by `VoiceSession`.
            ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. } => {}
            // Reactions (T66): `state/reactions.rs`.
            ServerMessage::ReactionChanged { .. } => self.reaction_changed(message),
            ServerMessage::ReactionCleared { .. } => self.reaction_cleared(message),
            // `reactors`, `pins` and the search are kept by the model.
            ServerMessage::Reactors { .. }
            | ServerMessage::Pins { .. }
            | ServerMessage::SearchResults { .. } => {}
            // Pins of the loaded messages (F219); the list of pinned messages
            // is kept by the model.
            ServerMessage::MessagePinned {
                channel_id,
                message_id,
            } => self.pin_changed(
                *channel_id,
                *message_id,
                disvoice_protocol::PinState::Pinned,
            ),
            ServerMessage::MessageUnpinned {
                channel_id,
                message_id,
            } => self.pin_changed(
                *channel_id,
                *message_id,
                disvoice_protocol::PinState::Unpinned,
            ),
        }
        // Reactions of the history page taken, if there is one (T66).
        self.page_reactions(message);
    }

    /// Adds a history page received by `Connection::fetch_history`.
    pub fn add_history(&mut self, channel_id: ChannelId, page: &HistoryPage) {
        let followed = self.renamed.followed(&page.messages);
        let messages = followed.as_deref().unwrap_or(&page.messages);
        self.chat_mut(channel_id).add_page(messages, page.older);
    }

    /// Notes locally the reading up to `message_id` (to also send to the
    /// server through `Connection::mark_read`).
    pub fn mark_read(&mut self, channel_id: ChannelId, message_id: MessageId) {
        self.chat_mut(channel_id).mark_read(message_id);
    }

    /// Identifier of the connected user.
    pub fn user_id(&self) -> UserId {
        self.me
    }

    /// Role of the connected user.
    pub fn role(&self) -> Role {
        self.role
    }

    /// Server name.
    pub fn name(&self) -> &ServerName {
        &self.name
    }

    /// Public or password-protected.
    pub fn access(&self) -> ServerAccess {
        self.access
    }

    /// Bitrate of new voice channels.
    pub fn default_bitrate(&self) -> Bitrate {
        self.default_bitrate
    }

    /// Categories, in display order.
    pub fn categories(&self) -> &[CategoryInfo] {
        &self.categories
    }

    /// Channels, first those outside a category then by category and position.
    pub fn channels(&self) -> &[ChannelInfo] {
        &self.channels
    }

    /// Ce canal existe-t-il encore ?
    #[cfg(feature = "share")]
    pub(crate) fn has_channel(&self, channel_id: ChannelId) -> bool {
        self.channels.iter().any(|known| known.id == channel_id)
    }

    /// Utilisateurs en ligne, par identifiant.
    pub fn users(&self) -> &[OnlineUser] {
        &self.users
    }

    /// Screen-share right of a voice channel (F119); `None` for a text
    /// or unknown channel.
    pub fn channel_share(&self, channel_id: ChannelId) -> Option<SharePolicy> {
        match self.channel(channel_id)?.kind {
            ChannelKind::Voice { share, .. } => Some(share),
            ChannelKind::Text => None,
        }
    }

    /// Is this user's microphone muted by an admin (F109)?
    pub fn is_server_muted(&self, user_id: UserId) -> bool {
        self.voice.is_muted(user_id)
    }

    /// Microphone and headset chosen in voice (F140); `None` outside voice.
    pub fn self_voice(&self, user_id: UserId) -> Option<SelfVoice> {
        self.voice.self_voice(user_id)
    }

    /// Screen shares in progress, in the order of their announcement (F120).
    pub fn shares(&self) -> &[ShareInfo] {
        &self.shares
    }

    /// Bitrate ceiling of a screen share (F125).
    pub fn share_max_bitrate(&self) -> VideoBitrate {
        self.share_max_bitrate
    }

    /// History of a channel (F53); `None` for an unknown channel.
    pub fn channel_history(&self, channel_id: ChannelId) -> Option<HistoryMode> {
        self.channel(channel_id).map(|channel| channel.history)
    }

    /// Access of a channel (F73); `None` for an unknown channel.
    pub fn channel_audience(&self, channel_id: ChannelId) -> Option<ChannelAudience> {
        self.channel(channel_id).map(|channel| channel.audience)
    }

    /// Channel of my layout, if it is there.
    pub(crate) fn channel(&self, channel_id: ChannelId) -> Option<&ChannelInfo> {
        self.channels
            .iter()
            .find(|channel| channel.id == channel_id)
    }

    /// Bitrate of a voice channel; `None` for a text or unknown channel.
    pub fn channel_bitrate(&self, channel_id: ChannelId) -> Option<Bitrate> {
        match self.channel(channel_id)?.kind {
            ChannelKind::Voice { bitrate, .. } => Some(bitrate),
            ChannelKind::Text => None,
        }
    }

    /// Voice channel of a user (F12).
    pub fn voice_channel_of(&self, user_id: UserId) -> Option<ChannelId> {
        self.voice.channel_of(user_id)
    }

    /// Voice channel where we ourselves are.
    pub fn active_voice_channel(&self) -> Option<ChannelId> {
        self.voice.channel_of(self.me)
    }

    /// Bitrate of the active voice channel, on which to set the encoder (F26).
    pub fn active_bitrate(&self) -> Option<Bitrate> {
        self.channel_bitrate(self.active_voice_channel()?)
    }

    /// Participants of a voice channel, by increasing identifier (F12).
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
        let mut message = message.clone();
        self.renamed.follow(&mut message);
        self.chat_mut(message.channel_id).created(message, me);
    }

    fn role_changed(&mut self, user_id: UserId, role: Role) {
        if user_id == self.me {
            self.role = role;
        }
        if let Some(user) = self.users.iter_mut().find(|user| user.user_id == user_id) {
            user.role = role;
        }
    }
}

#[cfg(test)]
mod tests;
