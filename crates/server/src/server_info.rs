//! Settings and layout of the server as sent to clients.

use disvoice_protocol::{
    AvatarId, Bitrate, CategoryInfo, ChannelId, ChannelInfo, ChannelPlayback, DirectPeers,
    FeatureState, FileLimits, GifLibraryState, MemberCount, OnlineUser, PriorityAttenuation,
    ProfileFeatures, Retention, RolesView, ServerFeatures, ServerName, ServerSnapshot, ShareInfo,
    StorageAlert, StorageLimits, ThemeId, UnreadCount, VideoLimits, VoiceState, WebcamInfo,
};

use crate::auth::password::{self, PasswordDigest};
use crate::config::MaxUsers;
use crate::music::Presence;
use crate::playback::settings::PlaybackSettings;
use crate::rights::{self, Viewer};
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
    /// Bitrate of new voice channels.
    pub(crate) default_bitrate: Bitrate,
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

/// Categories and channels, sorted for display.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    /// Categories by position.
    pub(crate) categories: Vec<CategoryInfo>,
    /// Channels by category (outside any category first) then position.
    pub(crate) channels: Vec<ChannelInfo>,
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
    /// Complete layout.
    pub(crate) layout: Layout,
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
    let layout = rights::visible_layout(viewer, &view.layout);
    let visible = |channel| layout.channels.iter().any(|known| known.id == channel);
    let readable = |channel| {
        layout.channels.iter().any(|known| {
            known.id == channel && rights::can_read_chat(viewer, rights::ChannelPolicy::of(known))
        })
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
        default_bitrate: view.settings.default_bitrate,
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
        member_count: view.member_count,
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
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use crate::rights::Powers;
    use crate::rights::fixtures::{Rank, roles_of};
    use disvoice_protocol::{
        ChannelAudience, ChannelKind, ChannelName, HistoryMode, Position, ServerMute, ShareAudio,
        ShareSource, UserId, VideoBitrate,
    };

    fn view() -> ServerView {
        let channel = |id: u64, audience| ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history: HistoryMode::SinceJoin,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        };
        let channels = [ChannelId::new(1).unwrap(), ChannelId::new(2).unwrap()];
        ServerView {
            settings: ServerSettings {
                name: ServerName::new("s").unwrap(),
                password: None,
                max_users: MaxUsers::DEFAULT,
                default_bitrate: Bitrate::DEFAULT,
                video: VideoLimits {
                    share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
                    ..VideoLimits::default()
                },
                priority_attenuation: PriorityAttenuation::from_percent(40).unwrap(),
                limits: crate::files::default_limits(),
                gif_library: GifLibraryState::Enabled,
                profile_features: ProfileFeatures::default(),
                direct: DirectFeatures::default(),
                direct_keep: Retention::Forever,
                server_photo: FeatureState::Enabled,
                link_previews: FeatureState::Enabled,
                playback: PlaybackSettings::default(),
            },
            program: Presence::Absent,
            layout: Layout {
                categories: Vec::new(),
                channels: vec![
                    channel(1, ChannelAudience::Everyone),
                    channel(2, ChannelAudience::Admins),
                ],
            },
            roles: roles_of(&[(1, Rank::Member)])
                .view_for(UserId::new(1).unwrap())
                .unwrap(),
            photo: None,
            theme: None,
            users: Vec::new(),
            voice_states: channels
                .map(|channel_id| VoiceState {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                    server_mute: ServerMute::Unmuted,
                    self_voice: disvoice_protocol::SelfVoice::Open,
                })
                .to_vec(),
            shares: channels
                .map(|channel_id| ShareInfo {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                    source: ShareSource::Window,
                    audio: ShareAudio::Silent,
                })
                .to_vec(),
            webcams: channels
                .map(|channel_id| WebcamInfo {
                    user_id: UserId::new(1).unwrap(),
                    channel_id,
                })
                .to_vec(),
            seat: None,
            playbacks: Vec::new(),
            unread: channels
                .map(|channel_id| UnreadCount {
                    channel_id,
                    count: 1,
                    mentions: 0,
                    everyone_mentions: 0,
                    replies: 0,
                })
                .to_vec(),
            conversation_unread: Vec::new(),
            direct_peers: DirectPeers::default(),
            alert: StorageAlert::None,
            member_count: MemberCount::new(1).unwrap(),
        }
    }

    fn viewer(powers: Powers) -> Viewer {
        Viewer::new(powers, HistoryFloor::default())
    }

    #[test]
    fn hidden_channels_vanish_with_their_presences_shares_and_unread() {
        let public = ChannelId::new(1).unwrap();
        let member = snapshot(viewer(Powers::member()), view());
        assert_eq!(member.channels.len(), 1);
        assert_eq!(member.voice_states.len(), 1);
        assert_eq!(member.shares.len(), 1);
        assert_eq!(member.webcams.len(), 1);
        assert_eq!(member.webcams[0].channel_id, public);
        assert_eq!(
            member.unread[..],
            [UnreadCount {
                channel_id: public,
                count: 1,
                mentions: 0,
                everyone_mentions: 0,
                replies: 0,
            }]
        );
        let admin = snapshot(viewer(Powers::admin()), view());
        assert_eq!(admin.channels.len(), 2);
        assert_eq!(admin.voice_states.len(), 2);
        assert_eq!(admin.shares.len(), 2);
        assert_eq!(admin.unread.len(), 2);
        assert_eq!(admin.video_limits.share_bitrate.kbps(), 6000);
        let others = VideoLimits {
            share_bitrate: VideoBitrate::DEFAULT,
            ..admin.video_limits
        };
        assert_eq!(others, VideoLimits::default());
        assert_eq!(admin.webcams.len(), 2);
        assert_eq!(admin.priority_attenuation_percent.percent(), 40);
    }

    /// F110: the guest sees the reserved channel, its presences and its shares,
    /// not its unread counts.
    #[test]
    fn guest_sees_the_voice_of_its_channel_without_its_unread() {
        let guest = Viewer {
            guest: ChannelId::new(2).ok(),
            ..viewer(Powers::member())
        };
        let seen = snapshot(guest, view());
        assert_eq!(seen.channels.len(), 2);
        assert_eq!(seen.voice_states.len(), 2);
        assert_eq!(seen.shares.len(), 2);
        assert_eq!(seen.webcams.len(), 2);
        assert_eq!(seen.unread.len(), 1);
    }

    /// F542: the switch of the server is what the clients read; music needs
    /// its program too, whatever the switch (F546).
    #[test]
    fn the_features_follow_the_switch_of_the_playback() {
        use FeatureState::{Disabled, Enabled};
        for (state, program, music) in [
            (Enabled, Presence::Absent, Disabled),
            (Disabled, Presence::Absent, Disabled),
            (Enabled, Presence::Connected, Enabled),
            (Disabled, Presence::Connected, Disabled),
        ] {
            let mut view = view();
            view.settings.playback.state = state;
            view.program = program;
            let seen = snapshot(viewer(Powers::member()), view);
            assert_eq!(seen.features.playback, state);
            assert_eq!(seen.features.music, music, "{state:?} {program:?}");
        }
    }
}
