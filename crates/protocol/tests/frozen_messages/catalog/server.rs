//! Connection, errors, voice and shares.

use disvoice_protocol::{ServerMessage as M, *};

use super::Examples;
use super::shared::*;
use super::state::{bare_snapshot, categories, channels, full_snapshot, share, users};

pub fn examples() -> Examples<M> {
    let mut all = connection();
    all.extend(errors());
    all.extend(errors_with_details());
    all.extend(users_and_places());
    all.extend(voice());
    all.extend(voice_ends());
    all.extend(sessions());
    all
}

fn connection() -> Examples<M> {
    let hello = |access| ServerMessage::Hello {
        protocol_version: 18,
        server_name: text("Chez nous"),
        access,
        challenge: Challenge::from_bytes([0x5c; 32]),
    };
    let welcome = |server, direct_policy, blocked: &[u64]| {
        ServerMessage::Welcome(Welcome {
            user_id: id(7),
            nickname: text("camille"),
            server,
            file_token: FileToken::from_bytes([0x6d; 32]),
            direct_policy,
            blocked: list(ids(blocked)),
        })
    };
    let gone = |reason| ServerMessage::Disconnected { reason };
    let banned = |expiry| gone(DisconnectReason::Banned { expiry });
    vec![
        ("public", hello(ServerAccess::Public)),
        ("protected", hello(ServerAccess::PasswordProtected)),
        (
            "full",
            welcome(full_snapshot(), DirectPolicy::Nobody, &[8, 9]),
        ),
        (
            "bare",
            welcome(bare_snapshot(), DirectPolicy::Everyone, &[]),
        ),
        (
            "",
            ServerMessage::Ack {
                request_id: REQUEST,
            },
        ),
        ("kicked", gone(DisconnectReason::Kicked)),
        ("banned", banned(BanExpiry::Permanent)),
        (
            "banned for a time",
            banned(BanExpiry::Until { at: later(0) }),
        ),
        ("replaced", gone(DisconnectReason::SessionReplaced)),
        ("shutdown", gone(DisconnectReason::ServerShutdown)),
    ]
}

fn error(error: ErrorCode) -> M {
    ServerMessage::Error {
        request_id: Some(REQUEST),
        error,
    }
}

fn errors() -> Examples<M> {
    let codes = [
        ErrorCode::MalformedMessage,
        ErrorCode::UnsupportedRequest,
        ErrorCode::AuthRequired,
        ErrorCode::AlreadyAuthenticated,
        ErrorCode::AuthenticationFailed,
        ErrorCode::WrongPassword,
        ErrorCode::PasswordRequired,
        ErrorCode::NicknameTaken,
        ErrorCode::ServerFull,
        ErrorCode::HandshakeTimeout,
        ErrorCode::Forbidden,
        ErrorCode::NotFound,
        ErrorCode::InvalidState,
        ErrorCode::InvalidAdminToken,
        ErrorCode::ShareLimitReached,
        ErrorCode::WebcamLimitReached,
        ErrorCode::DeletionsNotAllowed,
        ErrorCode::ConfigTooLarge,
        ErrorCode::ReactionLimitReached,
        ErrorCode::PinLimitReached,
        ErrorCode::FilesNotAllowed,
        ErrorCode::TooManyUploads,
        ErrorCode::UnknownUpload,
        ErrorCode::UploadIncomplete,
        ErrorCode::GifLibraryDisabled,
        ErrorCode::NotAGif,
        ErrorCode::TotalQuotaLocked,
        ErrorCode::ProfilePartDisabled,
        ErrorCode::NotAnImage,
        ErrorCode::DirectUnavailable,
        ErrorCode::ConversationReadOnly,
        ErrorCode::DirectMessagesDisabled,
        ErrorCode::GroupsDisabled,
        ErrorCode::ConversationFull,
        ErrorCode::ConversationLimitReached,
        ErrorCode::BlockLimitReached,
        ErrorCode::ServerPhotoDisabled,
        ErrorCode::InvalidTheme,
        ErrorCode::BackgroundTooLarge,
        ErrorCode::RoleCycle,
        ErrorCode::ChannelWouldOpen,
        ErrorCode::HoldsHiddenChannel,
        ErrorCode::ChannelWouldBeHidden,
        ErrorCode::Internal,
    ];
    // Each has the name of its own code.
    let named = |code: ErrorCode| -> (&'static str, M) {
        let written = serde_json::to_value(&code).unwrap();
        let name = written["code"].as_str().unwrap().to_owned();
        (name.leak(), error(code))
    };
    codes.into_iter().map(named).collect()
}

fn errors_with_details() -> Examples<M> {
    let invalid = |line| {
        error(ErrorCode::InvalidConfig {
            line,
            message: "champ inconnu".to_owned(),
        })
    };
    let quota = |scope| error(ErrorCode::StorageQuotaReached { scope });
    let banned = |expiry| error(ErrorCode::Banned { expiry });
    vec![
        (
            "unsupported version, before any request",
            ServerMessage::Error {
                request_id: None,
                error: ErrorCode::UnsupportedVersion { server_version: 18 },
            },
        ),
        ("banned", banned(BanExpiry::Permanent)),
        (
            "banned for a time",
            banned(BanExpiry::Until { at: later(0) }),
        ),
        (
            "too many attempts",
            error(ErrorCode::TooManyAttempts {
                retry_after_secs: 30,
            }),
        ),
        ("invalid configuration, line known", invalid(Some(12))),
        ("invalid configuration", invalid(None)),
        (
            "configuration changed meanwhile",
            error(ErrorCode::ConfigConflict {
                revision: ConfigRevision::from_bytes([0xe5; 32]),
            }),
        ),
        (
            "file too large",
            error(ErrorCode::FileTooLarge {
                max_bytes: int(10 * 1_048_576),
            }),
        ),
        ("quota of the server", quota(QuotaScope::Server)),
        ("quota of the member", quota(QuotaScope::Member)),
        (
            "avatar too large",
            error(ErrorCode::AvatarTooLarge {
                max_bytes: int(1_000),
            }),
        ),
        ("channels to confirm", confirmation(channels_impact())),
        (
            "deletion of a role to confirm",
            confirmation(ImpactKind::RoleDeleted {
                role_id: id(6),
                holders: int(3),
                closed: view_changes(),
            }),
        ),
    ]
}

fn confirmation(kind: ImpactKind) -> M {
    let impact = Box::new(Impact {
        id: ImpactId::from_bytes([0xd4; 32]),
        kind,
    });
    error(ErrorCode::ConfirmationRequired { impact })
}

fn view_changes() -> ViewChanges {
    ViewChanges {
        channels: list(vec![ViewChange {
            channel_id: id(4),
            before: list(ids(&[4])),
            after: list(ids(&[3, 4])),
        }]),
        total: 12,
    }
}

fn channels_impact() -> ImpactKind {
    let kept = |keep_files, keep_messages| Kept {
        keep_files,
        keep_messages,
    };
    ImpactKind::Channels {
        opened: view_changes(),
        shortened: KeepChanges {
            channels: list(vec![KeepChange {
                channel_id: id(4),
                before: kept(Retention::Forever, Retention::Days365),
                after: kept(Retention::Days30, Retention::Days90),
            }]),
            total: 5,
        },
        leaving: CleanupCount {
            messages: 340,
            files: 12,
            bytes: 5_000_000,
        },
    }
}

fn users_and_places() -> Examples<M> {
    let [full, bare] = <[OnlineUser; 2]>::try_from(users()).unwrap();
    let access = |access| ServerMessage::ServerAccessChanged { access };
    vec![
        ("full", ServerMessage::UserConnected { user: full }),
        ("bare", ServerMessage::UserConnected { user: bare }),
        ("", ServerMessage::UserDisconnected { user_id: id(8) }),
        (
            "",
            ServerMessage::ServerRenamed {
                name: text("Chez nous"),
            },
        ),
        ("public", access(ServerAccess::Public)),
        ("protected", access(ServerAccess::PasswordProtected)),
        (
            "full",
            ServerMessage::ViewRefreshed {
                server: full_snapshot(),
            },
        ),
        (
            "bare",
            ServerMessage::ViewRefreshed {
                server: bare_snapshot(),
            },
        ),
        (
            "",
            ServerMessage::LayoutChanged {
                categories: categories(),
                channels: channels(),
            },
        ),
    ]
}

fn voice() -> Examples<M> {
    let (user_id, channel_id) = (id(7), id(5));
    let joined = |server_mute, self_voice, speech, reason| ServerMessage::VoiceJoined {
        user_id,
        channel_id,
        server_mute,
        self_voice,
        speech,
        reason,
    };
    let speech = |state| ServerMessage::SpeechRightChanged {
        user_id,
        channel_id,
        state,
    };
    let speaking = |state| ServerMessage::SpeakingChanged {
        user_id,
        channel_id,
        state,
    };
    let own = |state| ServerMessage::SelfVoiceChanged {
        user_id,
        channel_id,
        state,
    };
    let mute = |state| ServerMessage::ServerMuteChanged { user_id, state };
    vec![
        (
            "joined",
            joined(
                ServerMute::Unmuted,
                SelfVoice::Open,
                SpeechRight::Allowed,
                VoiceJoinReason::Joined,
            ),
        ),
        (
            "moved",
            joined(
                ServerMute::Muted,
                SelfVoice::Muted,
                SpeechRight::ListenOnly,
                VoiceJoinReason::Moved,
            ),
        ),
        ("open", own(SelfVoice::Open)),
        ("muted", own(SelfVoice::Muted)),
        ("deafened", own(SelfVoice::Deafened)),
        ("allowed", speech(SpeechRight::Allowed)),
        ("listen only", speech(SpeechRight::ListenOnly)),
        ("speaking", speaking(SpeakingState::Speaking)),
        ("silent", speaking(SpeakingState::Silent)),
        ("muted", mute(ServerMute::Muted)),
        ("unmuted", mute(ServerMute::Unmuted)),
        ("", ServerMessage::VoiceMoved { channel_id }),
        ("", ServerMessage::ShareStarted { share: share() }),
    ]
}

fn voice_ends() -> Examples<M> {
    let (user_id, channel_id) = (id(7), id(5));
    let left = |reason| ServerMessage::VoiceLeft {
        user_id,
        channel_id,
        reason,
    };
    let stopped = |reason| ServerMessage::ShareStopped {
        user_id,
        channel_id,
        reason,
    };
    vec![
        ("left", left(VoiceLeaveReason::Left)),
        ("moved", left(VoiceLeaveReason::Moved)),
        ("removed", left(VoiceLeaveReason::Removed)),
        ("kicked", left(VoiceLeaveReason::Kicked)),
        ("banned", left(VoiceLeaveReason::Banned)),
        ("restricted", left(VoiceLeaveReason::Restricted)),
        ("disconnected", left(VoiceLeaveReason::Disconnected)),
        ("deleted", left(VoiceLeaveReason::Deleted)),
        ("stopped", stopped(ShareStopReason::Stopped)),
        ("source closed", stopped(ShareStopReason::SourceClosed)),
        ("left voice", stopped(ShareStopReason::LeftVoice)),
        ("not allowed", stopped(ShareStopReason::NotAllowed)),
        ("by an admin", stopped(ShareStopReason::StoppedByAdmin)),
    ]
}

fn sessions() -> Examples<M> {
    let sdp = || text("v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n");
    let track = |source| ServerMessage::VoiceTrack {
        source,
        mid: text("3"),
    };
    vec![
        (
            "",
            ServerMessage::SdpOffer {
                session: MediaSession::Voice,
                sdp: sdp(),
            },
        ),
        (
            "",
            ServerMessage::SdpAnswer {
                session: MediaSession::Screen,
                sdp: sdp(),
            },
        ),
        (
            "",
            ServerMessage::IceCandidate {
                session: MediaSession::Voice,
                candidate: text("candidate:1 1 udp 2130706431 127.0.0.1 50000 typ host"),
            },
        ),
        ("a member", track(TrackSource::Member { user_id: id(7) })),
        ("the music", track(TrackSource::Music)),
    ]
}
