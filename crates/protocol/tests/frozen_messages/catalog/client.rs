//! Connection, categories and channels, voice, shares, chat and moderation.

use disvoice_protocol::{ClientMessage as M, *};

use super::Examples;
use super::shared::*;

pub fn examples() -> Examples<M> {
    let mut all = connection();
    all.extend(places());
    all.extend(voice());
    all.extend(chat());
    all.extend(reactions_and_pins());
    all.extend(moderation());
    all
}

fn auth(password: Option<&str>, status: Status) -> M {
    ClientMessage::Auth(AuthRequest {
        protocol_version: 18,
        public_key: PublicKey::from_bytes([0xa1; 32]),
        nickname: text("camille"),
        password: password.map(text),
        signature: Signature::from_bytes([0xb2; 64]),
        status,
    })
}

fn connection() -> Examples<M> {
    vec![
        ("online", auth(None, Status::Online)),
        ("away, with a password", auth(Some("sésame"), Status::Away)),
        ("do not disturb", auth(None, Status::DoNotDisturb)),
        ("invisible", auth(None, Status::Invisible)),
        (
            "",
            ClientMessage::RedeemAdminToken {
                token: AdminToken::from_bytes([0xc3; 16]),
            },
        ),
    ]
}

fn places() -> Examples<M> {
    let confirmed = Some(ImpactId::from_bytes([0xd4; 32]));
    let create = |category_id, channel_type| ClientMessage::CreateChannel {
        category_id,
        name: text("discussion"),
        channel_type,
    };
    let moved = |category_id, confirmed| ClientMessage::MoveChannel {
        channel_id: id(4),
        category_id,
        position: Position(2),
        confirmed,
    };
    let delete = |confirmed| ClientMessage::DeleteCategory {
        category_id: id(3),
        confirmed,
    };
    vec![
        (
            "",
            ClientMessage::CreateCategory {
                name: text("Salons"),
            },
        ),
        (
            "",
            ClientMessage::RenameCategory {
                category_id: id(3),
                name: text("Jeux"),
            },
        ),
        (
            "",
            ClientMessage::MoveCategory {
                category_id: id(3),
                position: Position(0),
            },
        ),
        ("asked", delete(None)),
        ("confirmed", delete(confirmed)),
        (
            "text, in a category",
            create(Some(id(3)), ChannelType::Text),
        ),
        (
            "voice, out of any category",
            create(None, ChannelType::Voice),
        ),
        (
            "",
            ClientMessage::RenameChannel {
                channel_id: id(4),
                name: text("général"),
            },
        ),
        ("into a category", moved(Some(id(3)), None)),
        ("out of its category, confirmed", moved(None, confirmed)),
        ("", ClientMessage::DeleteChannel { channel_id: id(4) }),
    ]
}

fn voice() -> Examples<M> {
    let join = |self_voice| ClientMessage::JoinVoice {
        channel_id: id(5),
        self_voice,
    };
    let share = |source, audio| ClientMessage::StartShare { source, audio };
    let stop = |reason| ClientMessage::StopShare {
        user_id: id(7),
        reason,
    };
    let mute = |state| ClientMessage::ServerMute {
        user_id: id(8),
        state,
    };
    let mut all = vec![
        ("open", join(SelfVoice::Open)),
        ("muted", join(SelfVoice::Muted)),
        ("deafened", join(SelfVoice::Deafened)),
        ("", ClientMessage::LeaveVoice),
        (
            "",
            ClientMessage::SetSelfVoice {
                state: SelfVoice::Muted,
            },
        ),
        (
            "speaking",
            ClientMessage::SetSpeaking {
                state: SpeakingState::Speaking,
            },
        ),
        (
            "silent",
            ClientMessage::SetSpeaking {
                state: SpeakingState::Silent,
            },
        ),
        ("muted", mute(ServerMute::Muted)),
        ("unmuted", mute(ServerMute::Unmuted)),
        (
            "",
            ClientMessage::MoveVoice {
                user_id: id(8),
                channel_id: id(5),
            },
        ),
        ("", ClientMessage::RemoveFromVoice { user_id: id(8) }),
        (
            "screen with sound",
            share(ShareSource::Screen, ShareAudio::WithAudio),
        ),
        (
            "window without sound",
            share(ShareSource::Window, ShareAudio::Silent),
        ),
        ("requested", stop(ShareEnd::Requested)),
        ("source closed", stop(ShareEnd::SourceClosed)),
    ];
    all.extend(sessions());
    all
}

fn sessions() -> Examples<M> {
    let sdp = || text("v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\n");
    let roles = [
        TrackRole::ShareFull,
        TrackRole::ShareLight,
        TrackRole::ShareAudio,
        TrackRole::WebcamFull,
        TrackRole::WebcamLight,
        TrackRole::View { slot: int(0) },
        TrackRole::ViewAudio { slot: int(0) },
    ];
    let tracks = roles
        .into_iter()
        .enumerate()
        .map(|(rank, role)| OfferedTrack {
            mid: text(&rank.to_string()),
            role,
        });
    vec![
        (
            "voice",
            ClientMessage::SdpOffer {
                session: OfferSession::Voice,
                sdp: sdp(),
            },
        ),
        (
            "screen",
            ClientMessage::SdpOffer {
                session: OfferSession::Screen {
                    tracks: list(tracks.collect()),
                },
                sdp: sdp(),
            },
        ),
        (
            "",
            ClientMessage::SdpAnswer {
                session: MediaSession::Voice,
                sdp: sdp(),
            },
        ),
        (
            "",
            ClientMessage::IceCandidate {
                session: MediaSession::Screen,
                candidate: text("candidate:1 1 udp 2130706431 127.0.0.1 50000 typ host"),
            },
        ),
    ]
}

fn chat() -> Examples<M> {
    let send = |body: Option<&str>, files: &[u64], reply_to| ClientMessage::SendMessage {
        channel_id: id(4),
        content: OutgoingContent::new(body.map(text), UploadIds::new(ids(files)).unwrap()).unwrap(),
        reply_to,
    };
    let edit = |body: Option<&str>, files: &[u64]| ClientMessage::EditMessage {
        message_id: id(90),
        body: body.map(text),
        remove_attachments: FileIds::new(ids(files)).unwrap(),
    };
    let history = |anchor| ClientMessage::FetchHistory {
        channel_id: id(4),
        anchor,
    };
    let search = |scope, before| ClientMessage::SearchMessages {
        scope,
        query: text("réunion"),
        before,
    };
    vec![
        ("text", send(Some("Bonjour !\nÇa va ?"), &[], None)),
        ("files, in reply", send(None, &[31, 32], Some(id(88)))),
        ("text and a file", send(Some("voilà"), &[33], None)),
        ("text", edit(Some("Bonsoir !"), &[])),
        ("without text, a file removed", edit(None, &[41])),
        ("", ClientMessage::DeleteMessage { message_id: id(90) }),
        ("latest", history(HistoryAnchor::Latest)),
        (
            "before",
            history(HistoryAnchor::Before { message_id: id(90) }),
        ),
        (
            "after",
            history(HistoryAnchor::After { message_id: id(90) }),
        ),
        (
            "around",
            history(HistoryAnchor::Around { message_id: id(90) }),
        ),
        (
            "",
            ClientMessage::MarkRead {
                channel_id: id(4),
                message_id: id(90),
            },
        ),
        (
            "in a channel",
            search(SearchScope::Channel { channel_id: id(4) }, None),
        ),
        ("everywhere", search(SearchScope::Server, Some(id(90)))),
    ]
}

fn reactions_and_pins() -> Examples<M> {
    let (message_id, emoji) = (id(90), emoji("👍"));
    let pins = |before| ClientMessage::FetchPins {
        channel_id: id(4),
        before,
    };
    vec![
        ("", ClientMessage::AddReaction { message_id, emoji }),
        ("", ClientMessage::RemoveReaction { message_id, emoji }),
        ("", ClientMessage::ClearReaction { message_id, emoji }),
        ("", ClientMessage::FetchReactors { message_id, emoji }),
        ("", ClientMessage::PinMessage { message_id }),
        ("", ClientMessage::UnpinMessage { message_id }),
        ("latest", pins(None)),
        ("before", pins(Some(id(90)))),
    ]
}

fn moderation() -> Examples<M> {
    let ban = |duration| ClientMessage::Ban {
        user_id: id(8),
        duration,
    };
    vec![
        ("", ClientMessage::Kick { user_id: id(8) }),
        ("permanent", ban(BanDuration::Permanent)),
        (
            "temporary",
            ban(BanDuration::Temporary {
                seconds: BanSeconds::new(3_600).unwrap(),
            }),
        ),
        (
            "",
            ClientMessage::Unban {
                public_key: PublicKey::from_bytes([0xa1; 32]),
            },
        ),
        (
            "",
            ClientMessage::SetServerName {
                name: text("Chez nous"),
            },
        ),
        (
            "protected",
            ClientMessage::SetServerPassword {
                password: Some(text("sésame")),
            },
        ),
        (
            "public",
            ClientMessage::SetServerPassword { password: None },
        ),
    ]
}
