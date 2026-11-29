//! Forme exacte des trames ajoutées par la version 3 (V1.2).

use serde_json::{Value, json};

use crate::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

#[test]
fn signaling_names_its_session() {
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new("v=0\r\n").unwrap(),
        },
    };
    let value: Value = serde_json::to_value(&frame).unwrap();
    assert_eq!(
        value,
        json!({"request_id": 1, "type": "sdp_offer", "session": "screen", "sdp": "v=0\r\n"})
    );
    // Le champ est obligatoire : une trame de la version 2 est refusée.
    let old = json!({"request_id": 1, "type": "sdp_offer", "sdp": "v=0\r\n"});
    assert!(serde_json::from_value::<ClientFrame>(old).is_err());
}

#[test]
fn moderation_and_share_shapes() {
    let mute = ClientMessage::ServerMute {
        user_id: user(3),
        state: ServerMute::Muted,
    };
    assert_eq!(
        serde_json::to_value(&mute).unwrap(),
        json!({"type": "server_mute", "user_id": 3, "state": "muted"})
    );
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::WithAudio,
    };
    assert_eq!(
        serde_json::to_value(&start).unwrap(),
        json!({"type": "start_share", "source": "screen", "audio": "with_audio"})
    );
    let stopped = ServerMessage::ShareStopped {
        user_id: user(3),
        channel_id: ChannelId::new(2).unwrap(),
        reason: ShareStopReason::LeftVoice,
    };
    assert_eq!(
        serde_json::to_value(&stopped).unwrap(),
        json!({"type": "share_stopped", "user_id": 3, "channel_id": 2, "reason": "left_voice"})
    );
    let limit = ServerMessage::Error {
        request_id: Some(RequestId(4)),
        error: ErrorCode::ShareLimitReached,
    };
    assert_eq!(
        serde_json::to_value(&limit).unwrap()["error"],
        json!({"code": "share_limit_reached"})
    );
}

#[test]
fn unread_counts_mentions_apart() {
    let unread = UnreadCount {
        channel_id: ChannelId::new(2).unwrap(),
        count: 5,
        mentions: 2,
    };
    assert_eq!(
        serde_json::to_value(unread).unwrap(),
        json!({"channel_id": 2, "count": 5, "mentions": 2})
    );
}

#[test]
fn version_is_three() {
    assert_eq!(PROTOCOL_VERSION, 3);
}
