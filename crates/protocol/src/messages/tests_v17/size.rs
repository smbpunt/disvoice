//! The heaviest frames of version 17: the state received at the connection and
//! the settings of a scope. Their targets are in `docs/v1.16/requirements.md`.

use crate::*;

const CHANNELS: u64 = 100;
const USERS: u64 = 50;
/// What a state carries of what plays; the rest follows it.
const PLAYBACKS: u64 = 16;

/// Name of `count` times this character.
fn name<R: TextRule>(character: &str, count: usize) -> BoundedText<R> {
    BoundedText::new(character.repeat(count)).unwrap()
}

/// Number below 1,000 all different.
fn id<M>(rank: u64) -> Id<M> {
    Id::new(900 - rank).unwrap()
}

/// A voice channel with the longest value of everything, where one may do
/// everything, as an admin sees it.
fn channel(rank: u64, character: &str) -> ChannelInfo {
    ChannelInfo {
        id: id(rank),
        category_id: Some(id(rank % 10)),
        name: name(character, MAX_NAME_CHARS),
        kind: ChannelKind::Voice {
            bitrate: Bitrate::from_kbps(128).unwrap(),
        },
        position: Position(10),
        history: HistoryMode::SinceJoin,
        formatting: ChannelFormatting::Disabled,
        keep_files: Retention::Days365,
        keep_messages: Retention::Days365,
        can: ChannelActions::ALL,
        own_settings: Some(OwnSettings::new(15).unwrap()),
    }
}

fn user(rank: u64, character: &str) -> OnlineUser {
    OnlineUser {
        user_id: id(rank),
        nickname: Nickname::new(character.repeat(MAX_NICKNAME_CHARS)).unwrap(),
        standing: Standing {
            roles: HeldRoles::new(vec![id(0)]).unwrap(),
            protections: Protections::default(),
        },
        status: Status::DoNotDisturb,
        avatar: Some(AvatarId::new("a".repeat(32)).unwrap()),
    }
}

fn unread(rank: u64) -> UnreadCount {
    UnreadCount {
        channel_id: id(rank),
        count: 999,
        mentions: 9,
        everyone_mentions: 9,
        replies: 9,
    }
}

/// A share, with sound.
fn share(rank: u64) -> ShareInfo {
    ShareInfo {
        user_id: id(rank),
        channel_id: id(rank),
        source: ShareSource::Window,
        audio: ShareAudio::WithAudio,
    }
}

fn webcam(rank: u64) -> WebcamInfo {
    WebcamInfo {
        user_id: id(rank),
        channel_id: id(rank),
    }
}

fn playback(rank: u64, character: &str) -> ChannelPlayback {
    ChannelPlayback {
        channel_id: id(rank),
        media: PlaybackMedia::Video,
        current: CurrentPlayback {
            entry: PlaybackEntry {
                entry_id: id(rank),
                video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
                title: PreviewTitle::new(character.repeat(MAX_PREVIEW_TITLE_CHARS)).unwrap(),
                requester: PlaybackRequester {
                    user_id: id(rank),
                    nickname: Nickname::new(character.repeat(MAX_NICKNAME_CHARS)).unwrap(),
                },
                duration_ms: Some(PlaybackDuration::new(MAX_PLAYBACK_MS).unwrap()),
            },
            clock: PlaybackClock {
                state: PlaybackState::Playing,
                position_ms: PlaybackPosition::new(MAX_PLAYBACK_MS).unwrap(),
                speed: PlaybackSpeed::Faster,
            },
            note: Some(id(rank)),
            hold: None,
        },
    }
}

/// The roles that every server starts with, as an admin sees them.
fn roles(character: &str) -> RolesView {
    let kinds = [
        RoleKind::Admin,
        RoleKind::Custom,
        RoleKind::Visitor,
        RoleKind::Everyone,
    ];
    let list = kinds.into_iter().zip(1..).map(|(kind, rank)| RoleInfo {
        id: id(rank),
        name: name(character, MAX_ROLE_NAME_CHARS),
        color: RoleColor::Turquoise,
        kind,
    });
    let settings = (1..=4).map(|rank| RoleSettings {
        role_id: id(rank),
        parent_id: None,
        rights: ServerRights::new(ServerRight::ALL.to_vec()).unwrap(),
    });
    RolesView {
        list: RoleList::new(list.collect()).unwrap(),
        access: Access::Admin {
            settings: RoleSettingsList::new(settings.collect()).unwrap(),
        },
    }
}

/// The state of 100 channels, all with unread messages, and 50 connected
/// people, all in voice, sharing their screen and their webcam, 16 videos
/// playing, with the longest names.
fn welcome(character: &str) -> ServerMessage {
    let categories = (0..10).map(|rank| CategoryInfo {
        id: id(rank),
        name: name(character, MAX_NAME_CHARS),
        position: Position(10),
        own_settings: Some(OwnSettings::new(15).unwrap()),
    });
    let voice_states = (0..USERS).map(|rank| VoiceState {
        user_id: id(rank),
        channel_id: id(rank),
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Deafened,
        speech: crate::SpeechRight::ListenOnly,
    });
    let server = ServerSnapshot {
        name: name(character, MAX_NAME_CHARS),
        access: ServerAccess::PasswordProtected,
        categories: categories.collect(),
        channels: (0..CHANNELS).map(|rank| channel(rank, character)).collect(),
        roles: roles(character),
        users: (0..USERS).map(|rank| user(rank, character)).collect(),
        voice_states: voice_states.collect(),
        unread: (0..CHANNELS).map(unread).collect(),
        shares: (0..USERS).map(share).collect(),
        webcams: (0..USERS).map(webcam).collect(),
        playbacks: (0..PLAYBACKS)
            .map(|rank| playback(rank, character))
            .collect(),
        video_limits: VideoLimits::default(),
        priority_attenuation_percent: PriorityAttenuation::DEFAULT,
        file_limits: FileLimits::default(),
        gif_library: GifLibraryState::Enabled,
        storage_alert: StorageAlert::None,
        member_count: Some(MemberCount::new(1_000).unwrap()),
        profile_features: ProfileFeatures::default(),
        photo: Some(AvatarId::new("s".repeat(32)).unwrap()),
        theme: Some(ThemeId::from_bytes([7; 16])),
        features: ServerFeatures::default(),
        direct_peers: DirectPeers::default(),
    };
    ServerMessage::Welcome(Welcome {
        user_id: id(0),
        nickname: Nickname::new(character.repeat(MAX_NICKNAME_CHARS)).unwrap(),
        server,
        file_token: FileToken::from_bytes([3; 32]),
        direct_policy: DirectPolicy::Everyone,
        blocked: BlockedIds::default(),
    })
}

fn bytes(message: &ServerMessage) -> usize {
    serde_json::to_string(message).unwrap().len()
}

/// Target of `docs/v1.16/requirements.md`: with the longest names, whether
/// JSON writes their characters in one, two or four bytes.
#[test]
fn the_state_received_at_the_connection_fits_in_a_frame() {
    let sizes = ["m", "é", "😀"].map(|character| (character, bytes(&welcome(character))));
    println!("state received at the connection: {sizes:?}");
    for (character, size) in sizes {
        assert!(
            size < MAX_STATE_FRAME_BYTES,
            "names in {character}: {size} bytes"
        );
    }
}

/// Everything else stays in an ordinary frame: of what the state holds, the
/// channels alone, told again at each change.
#[test]
fn the_channels_alone_fit_in_an_ordinary_frame() {
    for character in ["m", "é", "😀"] {
        let ServerMessage::Welcome(Welcome { server, .. }) = welcome(character) else {
            panic!("a state expected");
        };
        let size = bytes(&ServerMessage::LayoutChanged {
            categories: server.categories,
            channels: server.channels,
        });
        println!("channels alone, names in {character}: {size}");
        assert!(size < MAX_FRAME_BYTES, "names in {character}: {size} bytes");
    }
}
