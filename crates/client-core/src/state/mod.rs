//! Local state of a server, kept up to date from `welcome` then from the
//! events received: layout, online users, messages,
//! unread messages and mentions (F152), voice presence, cuts, microphone/headset
//! state (F140) and announced shares.
//! Pure logic, no network.

mod chat;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
mod controls;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod conversations;
#[cfg(feature = "files")]
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod draft_files;
mod layout;
mod link_previews;
mod lookup;
mod near;
mod nicknames;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
mod peers;
#[cfg(feature = "share")]
mod pins;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
mod places;
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) mod playback;
mod priority;
mod profile;
mod reactions;
pub(crate) mod rights;
pub(crate) mod role;
pub use role::Role;
#[cfg(feature = "share")]
pub(crate) mod roles;
#[cfg(feature = "share")]
pub(crate) mod search;
pub(crate) mod shown;
mod theme;
mod unread;
mod video;

pub use video::WantedOfMine;
mod voice;
pub use voice::MicLock;
mod window;

use std::collections::HashMap;
use std::time::Instant;

use disvoice_protocol::{
    AvatarId, CategoryInfo, ChannelId, ChannelInfo, ChatMessage, FileLimits, GifLibraryState,
    LinkPreviewSettings, MemberCount, Nickname, OnlineUser, PriorityAttenuation, ProfileFeatures,
    RolesView, ServedViews, ServerAccess, ServerMessage, ServerName, ServerSnapshot, ShareInfo,
    StorageAlert, ThemeId, UserId, VideoLimits, WebcamInfo,
};

use crate::connection::Welcome;
use crate::requests::HistoryPage;
use chat::ChannelChat;
#[cfg(any(feature = "share", test))]
pub(crate) use chat::PlacePins;
use controls::DirectControls;
#[cfg(feature = "share")]
pub(crate) use controls::{DirectChoice, Entry};
use conversations::Conversations;
#[cfg(test)]
pub(crate) use link_previews::fixtures as preview_fixtures;
use nicknames::Renamed;
use peers::{Counted, Peers};
#[cfg(feature = "share")]
pub(crate) use pins::{PinAnswer, PinCursor, PinList, PinRefusal, PinRequests, Pinned};
use playback::Playbacks;
use voice::VoicePresence;
#[cfg(feature = "share")]
pub(crate) use {places::PlaceInfo, reactions::Chip, window::WindowPlace};

/// What the client knows about a server it is connected to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    me: UserId,
    /// My nickname on this server, the server's (F279).
    nickname: Nickname,
    /// Members whose nickname, picture or roles changed during the session
    /// (F280, F300, F617).
    renamed: Renamed,
    /// The roles, and what they let me do.
    roles: RolesView,
    name: ServerName,
    access: ServerAccess,
    categories: Vec<CategoryInfo>,
    channels: Vec<ChannelInfo>,
    users: Vec<OnlineUser>,
    chats: HashMap<ChannelId, ChannelChat>,
    /// My direct messages (F323).
    conversations: Conversations,
    /// The members I blocked, my refusal, what the server enables (F335
    /// to F340).
    controls: DirectControls,
    voice: VoicePresence,
    shares: Vec<ShareInfo>,
    /// Webcams that are on (F478).
    webcams: Vec<WebcamInfo>,
    /// Who watches each share, as far as I may know it (F460).
    share_watchers: HashMap<UserId, Vec<UserId>>,
    /// Limits of the videos, for the whole server (F125, F470 to F473).
    video_limits: VideoLimits,
    wanted: WantedOfMine,
    /// My views served less than I ask (F487), as the server last said.
    lowered: ServedViews,
    /// How much a priority speaker lowers the others, as the server last
    /// said (F437).
    priority_attenuation: PriorityAttenuation,
    file_limits: FileLimits,
    gif_library: GifLibraryState,
    storage_alert: StorageAlert,
    profile_features: ProfileFeatures,
    /// Identities ever connected, bans included (F314).
    member_count: Option<MemberCount>,
    /// Picture of the server, as it last said (F363).
    photo: Option<AvatarId>,
    /// Theme of the server, as it last said (F506).
    theme: Option<ThemeId>,
    /// Messages in my direct message with each member (F373).
    peers: Peers,
    /// Music and videos of the voice channels (F514 to F543).
    playbacks: Playbacks,
    /// Settings of the link previews, once the server told them (F398).
    link_preview_settings: Option<LinkPreviewSettings>,
}

impl ServerState {
    /// Initial state, taken from the server's welcome.
    pub fn from_welcome(welcome: &Welcome) -> Self {
        Self::from_welcome_at(welcome, Instant::now())
    }

    /// Same, for a welcome that arrived at `now`.
    pub(crate) fn from_welcome_at(welcome: &Welcome, now: Instant) -> Self {
        let me = (welcome.user_id, welcome.nickname.clone());
        let mut state = Self::from_snapshot(me, &welcome.server, now);
        state.controls = DirectControls::new(
            welcome.blocked.as_slice(),
            welcome.direct_policy,
            welcome.server.features,
        );
        state
    }

    fn from_snapshot(
        (me, nickname): (UserId, Nickname),
        server: &ServerSnapshot,
        now: Instant,
    ) -> Self {
        let (chats, conversations) = places::announced_chats(server);
        Self {
            me,
            nickname,
            renamed: Renamed::default(),
            roles: server.roles.clone(),
            name: server.name.clone(),
            access: server.access,
            categories: server.categories.clone(),
            channels: server.channels.clone(),
            users: near::by_id(&server.users),
            chats,
            conversations,
            controls: DirectControls::served(server.features),
            voice: VoicePresence::new(me, &server.voice_states),
            shares: server.shares.clone(),
            webcams: server.webcams.clone(),
            share_watchers: HashMap::new(),
            video_limits: server.video_limits,
            wanted: WantedOfMine::default(),
            lowered: ServedViews::default(),
            priority_attenuation: server.priority_attenuation_percent,
            file_limits: server.file_limits,
            gif_library: server.gif_library,
            storage_alert: server.storage_alert,
            profile_features: server.profile_features,
            member_count: server.member_count,
            photo: server.photo.clone(),
            theme: server.theme,
            peers: Peers::new(&server.direct_peers),
            playbacks: Playbacks::announced(&server.playbacks, now),
            link_preview_settings: None,
        }
    }

    /// Updates the state with a server message.
    pub fn apply(&mut self, message: &ServerMessage) {
        self.apply_at(message, Instant::now());
    }

    /// Same, for a message that arrived at `now`.
    pub(crate) fn apply_at(&mut self, message: &ServerMessage, now: Instant) {
        match message {
            ServerMessage::UserConnected { user } => self.user_connected(user),
            ServerMessage::UserDisconnected { user_id } => self.user_left(*user_id),
            ServerMessage::Roles(event) => self.role_event(event),
            ServerMessage::ServerRenamed { name } => self.name = name.clone(),
            ServerMessage::ServerAccessChanged { access } => self.access = *access,
            ServerMessage::ViewRefreshed { server } => self.view_refreshed(server, now),
            ServerMessage::LayoutChanged {
                categories,
                channels,
            } => self.layout_changed(categories, channels),
            ServerMessage::MessageCreated { message } => self.message_created(message),
            ServerMessage::MessageEdited { message } => self.message_edited(message),
            ServerMessage::MessageDeleted {
                channel_id,
                message_id,
            } => {
                self.chat_mut(*channel_id).deleted(*message_id);
                self.conversation_deleted(*channel_id, *message_id);
                self.count_peer(*channel_id, Counted::Deleted);
            }
            ServerMessage::History(history) => self.history_page(history),
            // Connection and responses: handled by `Connection`.
            ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::Config(_)
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. } => {}
            // Protocol 14 (music and videos): `playback.rs`.
            ServerMessage::Playback(event) => self.playback_event(event, now),
            // Protocols 16 and 17: pages of the administration, not a state.
            ServerMessage::Members(_) | ServerMessage::Settings(_) => {}
            // Protocol 13 (theme of the server): `theme.rs`.
            ServerMessage::Theme(event) => self.theme_event(event),
            // Protocol 12 (several videos): `video.rs`.
            ServerMessage::Video(event) => self.video_event(event),
            // Protocol 11 (priority speaker): `priority.rs`.
            ServerMessage::Priority(event) => self.priority_event(event),
            // Protocol 10 (link previews): `link_previews.rs`.
            ServerMessage::LinkPreview(event) => self.link_preview_event(event),
            // Protocol 9 (direct messages): `places.rs`.
            ServerMessage::Direct(event) => self.direct_event(event),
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
                speech,
                ..
            } => {
                let told = (*server_mute, *self_voice, *speech);
                self.voice.joined(*user_id, *channel_id, told);
                self.follow_queues_told(*user_id);
            }
            ServerMessage::SelfVoiceChanged { user_id, state, .. } => {
                self.voice.self_voice_changed(*user_id, *state);
            }
            ServerMessage::SpeechRightChanged { user_id, state, .. } => {
                self.voice.speech_right_changed(*user_id, *state);
            }
            ServerMessage::ServerMuteChanged { user_id, state } => {
                self.voice.mute_changed(*user_id, *state);
            }
            ServerMessage::ShareStarted { share } => self.share_started(*share),
            ServerMessage::ShareStopped { user_id, .. } => self.share_stopped(*user_id),
            ServerMessage::FileLimitsChanged { limits } => self.file_limits = *limits,
            ServerMessage::GifLibraryChanged { state } => self.gif_library = *state,
            // Signal to the voice transport: the presence follows through
            // `voice_left` and `voice_joined`.
            ServerMessage::VoiceMoved { .. } => {}
            ServerMessage::VoiceLeft { user_id, .. } => {
                self.voice.left(*user_id);
                self.follow_queues_told(*user_id);
            }
            ServerMessage::SpeakingChanged {
                user_id,
                channel_id,
                state,
            } => self.voice.speaking_changed(*user_id, *channel_id, *state),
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
        self.renamed.seen_on(&page.messages);
        let followed = self.renamed.followed(&page.messages);
        let messages = followed.as_deref().unwrap_or(&page.messages);
        self.chat_mut(channel_id).add_page(messages, page.older);
    }

    /// Identifier of the connected user.
    pub fn user_id(&self) -> UserId {
        self.me
    }

    /// Server name.
    pub fn name(&self) -> &ServerName {
        &self.name
    }

    /// Categories, in display order.
    pub fn categories(&self) -> &[CategoryInfo] {
        &self.categories
    }

    /// Channels, first those outside a category then by category and position.
    pub fn channels(&self) -> &[ChannelInfo] {
        &self.channels
    }

    /// Online users, by identifier.
    pub fn users(&self) -> &[OnlineUser] {
        &self.users
    }

    fn chat_mut(&mut self, channel_id: ChannelId) -> &mut ChannelChat {
        self.chats.entry(channel_id).or_default()
    }

    fn message_created(&mut self, message: &ChatMessage) {
        let me = self.me;
        self.renamed.seen_on(std::slice::from_ref(message));
        let mut message = message.clone();
        self.renamed.follow(&mut message);
        self.admit(&mut message);
        // A conversation listed follows its last message (F323).
        self.conversations.message_created(&message);
        self.count_peer(message.channel_id, Counted::Created);
        let counts = self.counts(&message);
        let chat = self.chat_mut(message.channel_id);
        if counts {
            chat.created(message, me);
        } else {
            chat.shown_only(message);
        }
    }
}

#[cfg(test)]
mod tests;
