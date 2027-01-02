//! What a session learns when it enters: channels, members, roles, settings.

use disvoice_protocol::*;

use super::shared::*;

/// What is played in the voice channels.
pub fn current(hold: Option<PlaybackHold>, state: PlaybackState) -> CurrentPlayback {
    CurrentPlayback {
        entry: queued(70),
        clock: PlaybackClock {
            state,
            position_ms: int(61_500),
            speed: PlaybackSpeed::Normal,
        },
        note: hold.is_none().then(|| id(90)),
        hold,
    }
}

/// A piece or a video of the queue; the odd ones are of unknown length.
pub fn queued(number: u64) -> PlaybackEntry {
    PlaybackEntry {
        entry_id: id(number),
        video_id: text("abcdefghijk"),
        title: text("Une valse"),
        requester: PlaybackRequester {
            user_id: id(7),
            nickname: text("camille"),
        },
        duration_ms: number.is_multiple_of(2).then(|| int(212_000)),
    }
}

pub fn standing(roles: &[u64], protections: &[Protection]) -> Standing {
    Standing {
        roles: list(ids(roles)),
        protections: list(protections.to_vec()),
    }
}

pub fn every_protection() -> Standing {
    standing(
        &[1, 6, 3],
        &[
            Protection::Admin,
            Protection::ManageMembers,
            Protection::GiveRoles,
        ],
    )
}

pub fn users() -> Vec<OnlineUser> {
    vec![
        OnlineUser {
            user_id: id(7),
            nickname: text("camille"),
            standing: every_protection(),
            status: Status::Online,
            avatar: Some(text("a7")),
        },
        OnlineUser {
            user_id: id(8),
            nickname: text("sacha"),
            standing: standing(&[3], &[]),
            status: Status::Away,
            avatar: None,
        },
    ]
}

pub fn categories() -> Vec<CategoryInfo> {
    vec![
        CategoryInfo {
            id: id(3),
            name: text("Salons"),
            position: Position(0),
            own_settings: None,
        },
        CategoryInfo {
            id: id(2),
            name: text("Jeux"),
            position: Position(1),
            own_settings: Some(int(2)),
        },
    ]
}

/// A voice channel with every action, then a text channel for each action, which
/// is the only one allowed there.
pub fn channels() -> Vec<ChannelInfo> {
    let mut channels = vec![ChannelInfo {
        id: id(5),
        category_id: None,
        name: text("Salon vocal"),
        kind: ChannelKind::Voice {
            bitrate: Bitrate::from_kbps(96).unwrap(),
        },
        position: Position(0),
        history: HistoryMode::Full,
        formatting: ChannelFormatting::Disabled,
        keep_files: Retention::Days365,
        keep_messages: Retention::Days7,
        can: ChannelActions::ALL,
        own_settings: Some(int(3)),
    }];
    let texts = ACTIONS.into_iter().enumerate();
    channels.extend(texts.map(|(rank, action)| ChannelInfo {
        id: id(10 + rank as u64),
        category_id: Some(id(3)),
        name: text("discussion"),
        kind: ChannelKind::Text,
        position: Position(rank as u32),
        history: HistoryMode::SinceJoin,
        formatting: ChannelFormatting::Enabled,
        keep_files: RETENTIONS[rank % RETENTIONS.len()],
        keep_messages: Retention::Forever,
        can: [action].into_iter().collect(),
        own_settings: None,
    }));
    channels
}

pub fn share() -> ShareInfo {
    ShareInfo {
        user_id: id(7),
        channel_id: id(5),
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    }
}

pub fn video_limits() -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P1440).unwrap(),
        share_frame_rate: FrameRate::Fps60,
        share_bitrate: VideoBitrate::from_kbps(8_000).unwrap(),
        webcam_definition: WebcamDefinition::new(VideoDefinition::P1080).unwrap(),
        webcam_bitrate: int(3_000),
        webcams_per_channel: int(8),
    }
}

/// Only the last feature is off: the fields cannot be mixed up unnoticed.
pub fn features() -> ServerFeatures {
    ServerFeatures {
        direct_messages: FeatureState::Enabled,
        groups: FeatureState::Enabled,
        server_photo: FeatureState::Enabled,
        link_previews: FeatureState::Enabled,
        playback: FeatureState::Enabled,
        music: FeatureState::Disabled,
    }
}

pub fn roles_view(access: Access) -> RolesView {
    let kinds = [
        RoleKind::Admin,
        RoleKind::Visitor,
        RoleKind::Everyone,
        RoleKind::Custom,
    ];
    // Custom roles then, until every color is there.
    let kinds = kinds.into_iter().chain([RoleKind::Custom; 5]);
    let roles = kinds.zip(COLORS).zip(1..);
    let roles = roles.map(|((kind, color), number)| RoleInfo {
        id: id(number),
        name: text(&format!("Rôle {number}")),
        color,
        kind,
    });
    RolesView {
        list: list(roles.collect()),
        access,
    }
}

pub fn admin_access() -> Access {
    let settings = |role_id, parent_id, rights: &[ServerRight]| RoleSettings {
        role_id,
        parent_id,
        rights: list(rights.to_vec()),
    };
    Access::Admin {
        settings: list(vec![
            settings(id(3), None, &[]),
            settings(id(4), Some(id(3)), &RIGHTS),
        ]),
    }
}

pub fn member_access() -> Access {
    Access::Member {
        rights: list(vec![ServerRight::SeeMembers, ServerRight::GiveRoles]),
        may_give: list(ids(&[4])),
    }
}

/// State of the server with everything in it.
pub fn full_snapshot() -> ServerSnapshot {
    let limits = NearLimit::new(Some(int(91)), Some(int(40)), int(80));
    ServerSnapshot {
        name: text("Chez nous"),
        access: ServerAccess::PasswordProtected,
        categories: categories(),
        channels: channels(),
        roles: roles_view(admin_access()),
        users: users(),
        voice_states: vec![VoiceState {
            user_id: id(7),
            channel_id: id(5),
            server_mute: ServerMute::Muted,
            self_voice: SelfVoice::Deafened,
            speech: SpeechRight::ListenOnly,
        }],
        unread: vec![unread(4)],
        shares: vec![share()],
        webcams: vec![WebcamInfo {
            user_id: id(8),
            channel_id: id(5),
        }],
        playbacks: vec![ChannelPlayback {
            channel_id: id(5),
            media: PlaybackMedia::Music,
            current: current(None, PlaybackState::Playing),
        }],
        video_limits: video_limits(),
        priority_attenuation_percent: PriorityAttenuation::from_percent(70).unwrap(),
        file_limits: FileLimits {
            max_file_bytes: int(10 * 1_048_576),
        },
        gif_library: GifLibraryState::Enabled,
        storage_alert: StorageAlert::NearLimit(limits.unwrap()),
        member_count: Some(int(41)),
        profile_features: ProfileFeatures {
            photos: FeatureState::Enabled,
            links: FeatureState::Enabled,
            taglines: FeatureState::Disabled,
        },
        photo: Some(text("s1")),
        theme: Some(ThemeId::from_bytes([0x17; 16])),
        features: features(),
        direct_peers: list(vec![DirectPeer {
            user_id: id(8),
            messages: int(340),
        }]),
    }
}

/// State of an empty server.
pub fn bare_snapshot() -> ServerSnapshot {
    ServerSnapshot {
        access: ServerAccess::Public,
        categories: Vec::new(),
        channels: Vec::new(),
        roles: roles_view(member_access()),
        users: Vec::new(),
        voice_states: Vec::new(),
        unread: Vec::new(),
        shares: Vec::new(),
        webcams: Vec::new(),
        playbacks: Vec::new(),
        gif_library: GifLibraryState::Disabled,
        storage_alert: StorageAlert::None,
        member_count: None,
        photo: None,
        theme: None,
        direct_peers: list(Vec::new()),
        ..full_snapshot()
    }
}

pub fn unread(channel: u64) -> UnreadCount {
    UnreadCount {
        channel_id: id(channel),
        count: 9,
        mentions: 3,
        everyone_mentions: 0,
        replies: 2,
    }
}
