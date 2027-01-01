//! Settings and layout of the server as sent to clients.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{
    AvatarId, CategoryId, CategoryName, ChannelId, ChannelName, ChannelPlayback, ChannelType,
    DirectPeers, FeatureState, FileLimits, GifLibraryState, MemberCount, OnlineUser, Position,
    PriorityAttenuation, ProfileFeatures, Retention, RolesView, ServerFeatures, ServerName,
    ServerSnapshot, ShareInfo, StorageAlert, StorageLimits, ThemeId, UnreadCount, VideoLimits,
    VoiceState, WebcamInfo,
};

use crate::auth::password::{self, PasswordDigest};
use crate::channel_settings::{DefaultSettings, OwnSettings};
use crate::config::MaxUsers;
use crate::music::Presence;
use crate::playback::settings::PlaybackSettings;
use crate::rights::members::sees_member_count;
use crate::rights::{self, Channels, Viewer};
use crate::storage::StoreError;

/// Modifiable settings of the server, as stored in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerSettings {
    /// Server name.
    pub(crate) name: ServerName,
    /// Hashed password; `None` for a public server.
    pub(crate) password: Option<PasswordDigest>,
    /// Maximum number of connected users, re-read at each connection.
    pub(crate) max_users: MaxUsers,
    /// Limits of the videos (F125, F470, F472, F473).
    pub(crate) video: VideoLimits,
    /// How much a priority speaker lowers the others, for the whole server
    /// (F437).
    pub(crate) priority_attenuation: PriorityAttenuation,
    /// Maximum size of a file and quotas (F259).
    pub(crate) limits: StorageLimits,
    /// Is the GIF library enabled (F252)?
    pub(crate) gif_library: GifLibraryState,
    /// Parts of the profile enabled, section `[profile]` (F312).
    pub(crate) profile_features: ProfileFeatures,
    /// Direct messages and groups enabled, section `[direct_messages]`
    /// (F340, F367).
    pub(crate) direct: DirectFeatures,
    /// How long the direct messages are kept, `keep` of section
    /// `[direct_messages]` (F367, F368).
    pub(crate) direct_keep: Retention,
    /// Is the picture of the server shown and changeable, `server_photo` of
    /// the file (F366, F367)?
    pub(crate) server_photo: FeatureState,
    /// Are the link previews loaded, written, sent and served, `enabled` of
    /// `[link_previews]` (F399)? Their lists are read apart
    /// (`link_preview::settings`).
    pub(crate) link_previews: FeatureState,
    /// Music and videos, section `[playback]` (F542, F545).
    pub(crate) playback: PlaybackSettings,
}

impl ServerSettings {
    /// Parts of the server switched on or off, as the protocol carries them
    /// in `welcome` and `server_features_changed` (F340, F366). Music needs
    /// its program too (F546).
    pub(crate) fn features(&self, program: Presence) -> ServerFeatures {
        ServerFeatures {
            direct_messages: self.direct.messages,
            groups: self.direct.groups,
            server_photo: self.server_photo,
            link_previews: self.link_previews,
            playback: self.playback.state,
            music: match program {
                Presence::Connected => self.playback.state,
                Presence::Absent => FeatureState::Disabled,
            },
        }
    }
}

/// Direct messages and groups switched on or off by the server (F340,
/// F367): both enabled by default. Disabling erases nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DirectFeatures {
    /// Direct messages, groups included.
    pub(crate) messages: FeatureState,
    /// Groups, inside the direct messages.
    pub(crate) groups: FeatureState,
}

/// Categories and channels, sorted for display, with their settings as they are
/// stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Settings that everything follows (F611).
    pub(crate) defaults: DefaultSettings,
    /// Categories by position.
    pub(crate) categories: Vec<StoredCategory>,
    /// Channels by category (outside any category first) then position.
    pub(crate) channels: Vec<StoredChannel>,
}

/// A category, as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredCategory {
    /// Identifier.
    pub(crate) id: CategoryId,
    /// Displayed name.
    pub(crate) name: CategoryName,
    /// Position among the categories.
    pub(crate) position: Position,
    /// Its settings, those of the voice included even without a voice channel.
    pub(crate) own: OwnSettings,
}

/// A channel of the layout, as it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredChannel {
    /// Identifier.
    pub(crate) id: ChannelId,
    /// Parent category; `None` outside any category.
    pub(crate) category_id: Option<CategoryId>,
    /// Displayed name.
    pub(crate) name: ChannelName,
    /// Voice or text, which never changes.
    pub(crate) channel_type: ChannelType,
    /// Position among the channels of the same category.
    pub(crate) position: Position,
    /// Its settings.
    pub(crate) own: OwnSettings,
}

impl Layout {
    /// Would every session read the same settings in `other`, whatever the names
    /// and the order?
    pub(crate) fn is_set_like(&self, other: &Self) -> bool {
        type Placed<'a> = (Option<CategoryId>, &'a OwnSettings);
        fn settings(
            layout: &Layout,
        ) -> (
            &DefaultSettings,
            HashMap<CategoryId, &OwnSettings>,
            HashMap<ChannelId, Placed<'_>>,
        ) {
            let categories = layout.categories.iter().map(|c| (c.id, &c.own));
            let channels = layout.channels.iter();
            let channels = channels.map(|c| (c.id, (c.category_id, &c.own)));
            (&layout.defaults, categories.collect(), channels.collect())
        }
        settings(self) == settings(other)
    }
}

/// Reading of the server settings.
pub(crate) trait SettingsStore {
    /// Current settings.
    fn server_settings(&self) -> Result<ServerSettings, StoreError>;
}

/// Reading of the channel layout.
pub(crate) trait LayoutStore {
    /// Current layout.
    fn layout(&self) -> Result<Layout, StoreError>;
    /// Current layout, with what applies to each channel.
    fn channels_now(&self) -> Result<Arc<Channels>, StoreError>;
}

/// Most playbacks held by a snapshot, those of the voice channel of its reader
/// first: with the longest titles, more of them would not leave room for the
/// rest in a frame. Whoever receives that many is told all of them right after
/// (`PlaybackHandle::tell_all`).
pub(crate) const MAX_SNAPSHOT_PLAYBACKS: usize = 16;

/// The whole server state, before filtering according to what a session sees.
#[derive(Debug, Clone)]
pub(crate) struct ServerView {
    /// Settings.
    pub(crate) settings: ServerSettings,
    /// Is the music program connected (F546)?
    pub(crate) program: Presence,
    /// Every channel, with what applies to it.
    pub(crate) channels: Arc<Channels>,
    /// Roles as the reader sees them, and what they may do.
    pub(crate) roles: RolesView,
    /// Picture of the server as stored, shown only while enabled (F363,
    /// F366).
    pub(crate) photo: Option<AvatarId>,
    /// Theme of the server (F506).
    pub(crate) theme: Option<ThemeId>,
    /// Online users the session sees (F286).
    pub(crate) users: Vec<OnlineUser>,
    /// Presences in all voice channels.
    pub(crate) voice_states: Vec<VoiceState>,
    /// Screen shares in progress, all channels combined.
    pub(crate) shares: Vec<ShareInfo>,
    /// Webcams on, all channels combined.
    pub(crate) webcams: Vec<WebcamInfo>,
    /// Voice channel where the user of the session is.
    pub(crate) seat: Option<ChannelId>,
    /// What plays, all channels combined, by channel.
    pub(crate) playbacks: Vec<ChannelPlayback>,
    /// Unread counts of the session, all channels combined.
    pub(crate) unread: Vec<UnreadCount>,
    /// Unread counts of the conversations of the session, already bounded
    /// and read for them (F324).
    pub(crate) conversation_unread: Vec<UnreadCount>,
    /// Members the session wrote to the most in direct messages (F373).
    pub(crate) direct_peers: DirectPeers,
    /// Current storage alert, before filtering by role (F260).
    pub(crate) alert: StorageAlert,
    /// Identities that connected at least once (F314).
    pub(crate) member_count: MemberCount,
}

/// State sent in `welcome` and `view_refreshed`: only the channels that
/// `viewer` sees, with their presences and videos (F74), and the
/// unread counts of only the channels whose chat they read: a guest sees the voice
/// of a reserved channel, not its chat (F110); then those of their
/// conversations (F324).
pub(crate) fn snapshot(viewer: Viewer, view: ServerView) -> ServerSnapshot {
    let layout = rights::visible_layout(viewer, &view.channels);
    let visible = |channel| layout.channels.iter().any(|known| known.id == channel);
    let readable = |channel| {
        let policy = view.channels.policy(channel);
        policy.is_some_and(|policy| rights::can_read_chat(viewer, policy))
    };
    let mut voice_states = view.voice_states;
    voice_states.retain(|state| visible(state.channel_id));
    let mut shares = view.shares;
    shares.retain(|share| visible(share.channel_id));
    let mut webcams = view.webcams;
    webcams.retain(|webcam| visible(webcam.channel_id));
    let mut playbacks = view.playbacks;
    playbacks.retain(|playback| visible(playback.channel_id));
    keep_closest(&mut playbacks, view.seat);
    let unread = view
        .unread
        .into_iter()
        .filter(|count| readable(count.channel_id))
        .chain(view.conversation_unread)
        .collect();
    ServerSnapshot {
        name: view.settings.name.clone(),
        access: password::access(view.settings.password.as_ref()),
        categories: layout.categories,
        channels: layout.channels,
        roles: view.roles,
        users: view.users,
        voice_states,
        unread,
        shares,
        webcams,
        playbacks,
        video_limits: view.settings.video,
        priority_attenuation_percent: view.settings.priority_attenuation,
        file_limits: FileLimits {
            max_file_bytes: view.settings.limits.max_file_bytes,
        },
        gif_library: view.settings.gif_library,
        storage_alert: rights::storage_alert_for(viewer.powers, view.alert),
        member_count: sees_member_count(viewer.powers).then_some(view.member_count),
        profile_features: view.settings.profile_features,
        photo: rights::shown_server_photo(view.settings.server_photo, view.photo),
        theme: view.theme,
        features: view.settings.features(view.program),
        direct_peers: view.direct_peers,
    }
}

/// Bounds what a snapshot tells of the playbacks, that of their own voice
/// channel first: left out, its video would be over for its viewer.
fn keep_closest(playbacks: &mut Vec<ChannelPlayback>, seat: Option<ChannelId>) {
    playbacks.sort_by_key(|playback| Some(playback.channel_id) != seat);
    playbacks.truncate(MAX_SNAPSHOT_PLAYBACKS);
}

#[cfg(test)]
mod tests;
