//! Message serialization tests: JSON round trip of each variant and exact
//! shape of a few reference frames.

use serde_json::{Value, json};

use crate::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}
fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}
fn category(id: u64) -> CategoryId {
    CategoryId::new(id).unwrap()
}
fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}
fn sdp() -> SessionDescription {
    SessionDescription::new("v=0\r\no=- 0 0 IN IP4 127.0.0.1\r\n").unwrap()
}
fn candidate() -> IceCandidateLine {
    IceCandidateLine::new("candidate:1 1 udp 2130706431 192.0.2.1 7444 typ host").unwrap()
}
fn chat_message() -> ChatMessage {
    ChatMessage {
        id: message_id(9),
        channel_id: channel(2),
        author_id: user(1),
        author_nickname: Nickname::new("alice").unwrap(),
        content: MessageContent::text(MessageBody::new("salut").unwrap()),
        created_at: Timestamp(1_764_250_000_000),
        edited_at: None,
        mentions: MentionSet::Users {
            users: MentionedUsers::new(vec![user(4)]).unwrap(),
        },
        reply: None,
        pin: PinState::Unpinned,
    }
}
fn layout() -> (Vec<CategoryInfo>, Vec<ChannelInfo>) {
    let categories = vec![CategoryInfo {
        id: category(1),
        name: CategoryName::new("Jeux").unwrap(),
        position: Position(0),
    }];
    let channels = vec![ChannelInfo {
        id: channel(2),
        category_id: Some(category(1)),
        name: ChannelName::new("Salon").unwrap(),
        kind: ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share: SharePolicy::Admins,
        },
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience: ChannelAudience::Admins,
        formatting: ChannelFormatting::Enabled,
        files: FilePolicy::Admins,
        keep_files: Retention::Days30,
        keep_messages: Retention::Forever,
    }];
    (categories, channels)
}

fn all_client_messages() -> Vec<ClientMessage> {
    use ClientMessage::*;
    let name = || CategoryName::new("Jeux").unwrap();
    let body = || MessageBody::new("texte").unwrap();
    vec![
        Auth {
            protocol_version: PROTOCOL_VERSION,
            public_key: PublicKey::from_bytes([1; 32]),
            nickname: Nickname::new("alice").unwrap(),
            password: Some(ServerPassword::new("secret").unwrap()),
            signature: Signature::from_bytes([2; 64]),
        },
        RedeemAdminToken {
            token: AdminToken::from_bytes([3; 16]),
        },
        CreateCategory { name: name() },
        RenameCategory {
            category_id: category(1),
            name: name(),
        },
        MoveCategory {
            category_id: category(1),
            position: Position(2),
        },
        DeleteCategory {
            category_id: category(1),
        },
        CreateChannel {
            category_id: None,
            name: name(),
            channel_type: ChannelType::Text,
        },
        RenameChannel {
            channel_id: channel(2),
            name: name(),
        },
        MoveChannel {
            channel_id: channel(2),
            category_id: Some(category(1)),
            position: Position(0),
        },
        DeleteChannel {
            channel_id: channel(2),
        },
        SetChannelBitrate {
            channel_id: channel(2),
            bitrate: Bitrate::from_kbps(96).unwrap(),
        },
        SetChannelHistory {
            channel_id: channel(2),
            history: HistoryMode::Full,
        },
        SetChannelAudience {
            channel_id: channel(2),
            audience: ChannelAudience::Admins,
        },
        SetChannelShare {
            channel_id: channel(2),
            share: SharePolicy::Nobody,
        },
        JoinVoice {
            channel_id: channel(2),
            self_voice: crate::SelfVoice::Muted,
        },
        LeaveVoice,
        SetSelfVoice {
            state: crate::SelfVoice::Deafened,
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
            session: MediaSession::Voice,
            candidate: candidate(),
        },
        SetSpeaking {
            state: SpeakingState::Speaking,
        },
        ServerMute {
            user_id: user(4),
            state: disvoice_mute(),
        },
        MoveVoice {
            user_id: user(4),
            channel_id: channel(2),
        },
        RemoveFromVoice { user_id: user(4) },
        StartShare {
            source: ShareSource::Window,
            audio: ShareAudio::Silent,
        },
        StopShare { user_id: user(4) },
        WatchShare { user_id: user(4) },
        UnwatchShare,
        SendMessage {
            channel_id: channel(2),
            content: OutgoingContent::text(body()),
            reply_to: None,
        },
        EditMessage {
            message_id: message_id(9),
            body: Some(body()),
            remove_attachments: FileIds::default(),
        },
        DeleteMessage {
            message_id: message_id(9),
        },
        FetchHistory {
            channel_id: channel(2),
            anchor: HistoryAnchor::Before {
                message_id: message_id(9),
            },
        },
        MarkRead {
            channel_id: channel(2),
            message_id: message_id(9),
        },
        Kick { user_id: user(4) },
        Ban {
            user_id: user(4),
            duration: BanDuration::Temporary {
                seconds: BanSeconds::new(3600).unwrap(),
            },
        },
        Unban {
            public_key: PublicKey::from_bytes([3; 32]),
        },
        SetRole {
            user_id: user(4),
            role: Role::Admin,
        },
        SetServerName {
            name: ServerName::new("Chez nous").unwrap(),
        },
        SetServerPassword { password: None },
        GetConfig,
        PlanConfig {
            toml: config_text(),
            base_revision: ConfigRevision::from_bytes([4; 32]),
        },
        ApplyConfig {
            toml: config_text(),
            base_revision: ConfigRevision::from_bytes([4; 32]),
            deletions: DeletionPolicy::Allow,
        },
    ]
}

fn disvoice_mute() -> crate::ServerMute {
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

fn config_text() -> ConfigText {
    ConfigText::new("config_version = 2\nname = \"Chez nous\"\n").unwrap()
}

fn config_changes() -> Vec<ConfigChange> {
    vec![ConfigChange {
        action: ChangeAction::Delete,
        summary: ChangeSummary::new("supprime #général et ses 340 messages").unwrap(),
    }]
}

fn all_server_messages() -> Vec<ServerMessage> {
    use ServerMessage::*;
    let (categories, channels) = layout();
    let snapshot = ServerSnapshot {
        name: ServerName::new("Chez nous").unwrap(),
        access: ServerAccess::Public,
        default_bitrate: Bitrate::DEFAULT,
        categories: categories.clone(),
        channels: channels.clone(),
        users: vec![OnlineUser {
            user_id: user(1),
            nickname: Nickname::new("alice").unwrap(),
            role: Role::Member,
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
        share_max_bitrate: VideoBitrate::DEFAULT,
        file_limits: FileLimits::default(),
        gif_library: GifLibraryState::Enabled,
        storage_alert: crate::StorageAlert::None,
    };
    vec![
        Hello {
            protocol_version: PROTOCOL_VERSION,
            server_name: ServerName::new("Chez nous").unwrap(),
            access: ServerAccess::PasswordProtected,
            challenge: Challenge::from_bytes([5; 32]),
        },
        Welcome {
            user_id: user(1),
            role: Role::Admin,
            server: snapshot.clone(),
            file_token: FileToken::from_bytes([3; 32]),
        },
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
                role: Role::Member,
            },
        },
        UserDisconnected { user_id: user(1) },
        RoleChanged {
            user_id: user(1),
            role: Role::Admin,
        },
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
            user_id: user(1),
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
        ShareBitrateChanged {
            max_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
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
        History {
            channel_id: channel(2),
            messages: vec![chat_message()],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions: Vec::new(),
        },
        Config {
            toml: config_text(),
            revision: ConfigRevision::from_bytes([4; 32]),
        },
        ConfigPlan {
            revision: ConfigRevision::from_bytes([4; 32]),
            changes: config_changes(),
        },
        ConfigApplied {
            revision: ConfigRevision::from_bytes([5; 32]),
            changes: Vec::new(),
        },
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

#[test]
fn every_client_message_round_trips_inside_a_frame() {
    for (index, message) in all_client_messages().into_iter().enumerate() {
        let frame = ClientFrame {
            request_id: RequestId(u32::try_from(index).unwrap()),
            message,
        };
        let json = serde_json::to_string(&frame).unwrap();
        let back: ClientFrame = serde_json::from_str(&json).unwrap();
        assert_eq!(back, frame, "round trip of {json}");
    }
}

#[test]
fn every_server_message_round_trips() {
    for message in all_server_messages() {
        let json = serde_json::to_string(&message).unwrap();
        let back: ServerMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, message, "round trip of {json}");
    }
}

#[test]
fn client_frame_is_flat_and_typed() {
    let frame = ClientFrame {
        request_id: RequestId(3),
        message: ClientMessage::JoinVoice {
            channel_id: channel(2),
            self_voice: crate::SelfVoice::Open,
        },
    };
    let value: Value = serde_json::to_value(&frame).unwrap();
    assert_eq!(
        value,
        json!({"request_id": 3, "type": "join_voice", "channel_id": 2, "self_voice": "open"})
    );
}

#[test]
fn error_frame_shape() {
    let message = ServerMessage::Error {
        request_id: None,
        error: ErrorCode::TooManyAttempts {
            retry_after_secs: 30,
        },
    };
    let value: Value = serde_json::to_value(&message).unwrap();
    assert_eq!(
        value,
        json!({"type": "error", "request_id": null,
               "error": {"code": "too_many_attempts", "retry_after_secs": 30}})
    );
}

#[test]
fn channel_kind_shape() {
    let (_, channels) = layout();
    let value: Value = serde_json::to_value(&channels[0]).unwrap();
    assert_eq!(
        value["kind"],
        json!({"type": "voice", "bitrate": 64, "share": "admins"})
    );
}

#[test]
fn channel_policies_shape() {
    let (_, channels) = layout();
    let value: Value = serde_json::to_value(&channels[0]).unwrap();
    assert_eq!(value["history"], json!("since_join"));
    assert_eq!(value["audience"], json!("admins"));
    assert_eq!(HistoryMode::default(), HistoryMode::SinceJoin);
    assert_eq!(ChannelAudience::default(), ChannelAudience::Everyone);
    let error = ServerMessage::Error {
        request_id: None,
        error: ErrorCode::PasswordRequired,
    };
    let value: Value = serde_json::to_value(&error).unwrap();
    assert_eq!(value["error"], json!({"code": "password_required"}));
}

#[test]
fn auth_password_may_be_omitted() {
    let json = json!({
        "request_id": 1,
        "type": "auth",
        "protocol_version": 1,
        "public_key": "01".repeat(32),
        "nickname": "alice",
        "signature": "02".repeat(64),
    });
    let frame: ClientFrame = serde_json::from_value(json).unwrap();
    assert!(matches!(
        frame.message,
        ClientMessage::Auth { password: None, .. }
    ));
}

#[test]
fn invalid_values_are_rejected_at_deserialization() {
    let too_long = "x".repeat(MAX_MESSAGE_CHARS + 1);
    let cases = [
        json!({"request_id": 1, "type": "send_message", "channel_id": 2, "body": too_long}),
        json!({"request_id": 1, "type": "send_message", "channel_id": 0, "body": "a"}),
        json!({"request_id": 1, "type": "set_channel_bitrate", "channel_id": 2, "bitrate": 16}),
        json!({"request_id": 1, "type": "unknown_message"}),
        json!({"type": "leave_voice"}),
    ];
    for case in cases {
        assert!(
            serde_json::from_value::<ClientFrame>(case.clone()).is_err(),
            "{case} should be rejected"
        );
    }
}

/// A maximum-size SDP description, made of realistic lines, fits in a
/// WebSocket frame once serialized (line breaks escaped).
#[test]
fn largest_sdp_fits_in_a_frame() {
    let line = "a=ssrc:3957432721 msid:user-12 zac3aKN7XnyCYIfcMkVf\r\n";
    let text = line.repeat(MAX_SDP_CHARS / line.len());
    let message = ServerMessage::SdpOffer {
        session: MediaSession::Voice,
        sdp: SessionDescription::new(text).unwrap(),
    };
    let json = serde_json::to_string(&message).unwrap();
    assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
}

#[test]
fn unban_and_default_bitrate_shapes() {
    let unban = ClientMessage::Unban {
        public_key: PublicKey::from_bytes([0xab; 32]),
    };
    let value: Value = serde_json::to_value(&unban).unwrap();
    assert_eq!(value["type"], json!("unban"));
    assert_eq!(value["public_key"], json!("ab".repeat(32)));
    let changed = ServerMessage::DefaultBitrateChanged {
        bitrate: Bitrate::from_kbps(96).unwrap(),
    };
    let value: Value = serde_json::to_value(&changed).unwrap();
    assert_eq!(
        value,
        json!({"type": "default_bitrate_changed", "bitrate": 96})
    );
}
