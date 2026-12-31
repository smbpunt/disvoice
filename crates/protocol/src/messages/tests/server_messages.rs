//! Every server message, one value each, for the round trip of
//! `tests.rs`.

use super::*;

pub(super) fn disvoice_mute() -> crate::ServerMute {
    crate::ServerMute::Muted
}

fn share_info() -> ShareInfo {
    ShareInfo {
        user_id: user(4),
        channel_id: channel(2),
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    }
}

pub(super) fn config_text() -> ConfigText {
    ConfigText::new("config_version = 2\nname = \"Chez nous\"\n").unwrap()
}

fn config_changes() -> Vec<ConfigChange> {
    vec![ConfigChange {
        action: ChangeAction::Delete,
        summary: ChangeSummary::new("supprime #général et ses 340 messages").unwrap(),
    }]
}

pub(in crate::messages) fn all_server_messages() -> Vec<ServerMessage> {
    use ServerMessage::*;
    let (categories, channels) = layout();
    let snapshot = ServerSnapshot {
        playbacks: Vec::new(),
        name: ServerName::new("Chez nous").unwrap(),
        access: ServerAccess::Public,
        default_bitrate: Bitrate::DEFAULT,
        categories: categories.clone(),
        channels: channels.clone(),
        users: vec![OnlineUser {
            user_id: user(1),
            nickname: Nickname::new("alice").unwrap(),
            standing: crate::types::tests_v17::member(),
            status: Status::Invisible,
            avatar: Some(AvatarId::new("a1").unwrap()),
        }],
        voice_states: vec![VoiceState {
            user_id: user(1),
            channel_id: channel(2),
            server_mute: crate::ServerMute::Muted,
            self_voice: crate::SelfVoice::Deafened,
        }],
        unread: vec![UnreadCount {
            channel_id: channel(2),
            count: 3,
            mentions: 1,
            everyone_mentions: 1,
            replies: 0,
        }],
        shares: vec![share_info()],
        webcams: Vec::new(),
        video_limits: VideoLimits::default(),
        priority_attenuation_percent: PriorityAttenuation::DEFAULT,
        file_limits: FileLimits::default(),
        gif_library: GifLibraryState::Enabled,
        storage_alert: crate::StorageAlert::None,
        member_count: MemberCount::new(41).unwrap(),
        profile_features: ProfileFeatures::default(),
        photo: Some(AvatarId::new("s1").unwrap()),
        theme: Some(ThemeId::from_bytes([7; 16])),
        features: ServerFeatures::default(),
        direct_peers: DirectPeers::default(),
        roles: crate::types::tests_v17::roles_view(),
    };
    vec![
        Hello {
            protocol_version: PROTOCOL_VERSION,
            server_name: ServerName::new("Chez nous").unwrap(),
            access: ServerAccess::PasswordProtected,
            challenge: Challenge::from_bytes([5; 32]),
        },
        Welcome(crate::Welcome {
            user_id: user(1),
            nickname: Nickname::new("alice").unwrap(),
            server: snapshot.clone(),
            file_token: FileToken::from_bytes([3; 32]),
            direct_policy: DirectPolicy::Nobody,
            blocked: BlockedIds::new(vec![user(2), user(5)]).unwrap(),
        }),
        Ack {
            request_id: RequestId(7),
        },
        Error {
            request_id: Some(RequestId(7)),
            error: ErrorCode::Banned {
                expiry: BanExpiry::Permanent,
            },
        },
        Disconnected {
            reason: DisconnectReason::Banned {
                expiry: BanExpiry::Until {
                    at: Timestamp(1_764_250_000_000),
                },
            },
        },
        UserConnected {
            user: OnlineUser {
                user_id: user(1),
                nickname: Nickname::new("alice").unwrap(),
                standing: crate::types::tests_v17::member(),
                status: Status::Away,
                avatar: None,
            },
        },
        UserDisconnected { user_id: user(1) },
        Roles(RoleEvent::MemberRolesChanged {
            members: ChangedMembers::new(vec![MemberStanding {
                user_id: user(1),
                standing: crate::types::tests_v17::admin(),
            }])
            .unwrap(),
        }),
        ServerRenamed {
            name: ServerName::new("Autre").unwrap(),
        },
        ServerAccessChanged {
            access: ServerAccess::Public,
        },
        DefaultBitrateChanged {
            bitrate: Bitrate::from_kbps(96).unwrap(),
        },
        ViewRefreshed {
            server: snapshot.clone(),
        },
        LayoutChanged {
            categories,
            channels,
        },
        VoiceJoined {
            user_id: user(1),
            channel_id: channel(2),
            server_mute: crate::ServerMute::Unmuted,
            self_voice: crate::SelfVoice::Open,
            reason: crate::VoiceJoinReason::Moved,
        },
        VoiceLeft {
            user_id: user(1),
            channel_id: channel(2),
            reason: crate::VoiceLeaveReason::Kicked,
        },
        SelfVoiceChanged {
            user_id: user(1),
            channel_id: channel(2),
            state: crate::SelfVoice::Muted,
        },
        SdpOffer {
            session: MediaSession::Voice,
            sdp: sdp(),
        },
        SdpAnswer {
            session: MediaSession::Screen,
            sdp: sdp(),
        },
        IceCandidate {
            session: MediaSession::Screen,
            candidate: candidate(),
        },
        VoiceTrack {
            source: crate::TrackSource::Member { user_id: user(1) },
            mid: MediaId::new("0").unwrap(),
        },
        SpeakingChanged {
            user_id: user(1),
            channel_id: channel(2),
            state: SpeakingState::Silent,
        },
        ServerMuteChanged {
            user_id: user(1),
            state: crate::ServerMute::Muted,
        },
        VoiceMoved {
            channel_id: channel(2),
        },
        ShareStarted {
            share: share_info(),
        },
        ShareStopped {
            user_id: user(4),
            channel_id: channel(2),
            reason: ShareStopReason::NotAllowed,
        },
        MessageCreated {
            message: chat_message(),
        },
        MessageEdited {
            message: ChatMessage {
                edited_at: Some(Timestamp(1_764_250_001_000)),
                ..chat_message()
            },
        },
        MessageDeleted {
            channel_id: channel(2),
            message_id: message_id(9),
        },
        History(crate::History {
            channel_id: channel(2),
            messages: vec![chat_message()],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
            pins: crate::PinnedMessages::default(),
        }),
        Config(ConfigEvent::Config {
            toml: config_text(),
            revision: ConfigRevision::from_bytes([4; 32]),
        }),
        Config(ConfigEvent::ConfigPlan {
            revision: ConfigRevision::from_bytes([4; 32]),
            changes: config_changes(),
        }),
        Config(ConfigEvent::ConfigApplied {
            revision: ConfigRevision::from_bytes([5; 32]),
            changes: Vec::new(),
        }),
        Error {
            request_id: Some(RequestId(8)),
            error: ErrorCode::InvalidConfig {
                line: Some(3),
                message: "champ inconnu « x »".to_owned(),
            },
        },
        Error {
            request_id: Some(RequestId(9)),
            error: ErrorCode::ConfigConflict {
                revision: ConfigRevision::from_bytes([6; 32]),
            },
        },
        Error {
            request_id: None,
            error: ErrorCode::DeletionsNotAllowed,
        },
        Error {
            request_id: None,
            error: ErrorCode::ConfigTooLarge,
        },
        Error {
            request_id: Some(RequestId(10)),
            error: ErrorCode::ShareLimitReached,
        },
    ]
}
