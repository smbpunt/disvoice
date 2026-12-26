//! Exact shape of the frames added by version 3 (V1.2).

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
            session: OfferSession::Voice,
            sdp: SessionDescription::new("v=0\r\n").unwrap(),
        },
    };
    let value: Value = serde_json::to_value(&frame).unwrap();
    assert_eq!(
        value,
        json!({"request_id": 1, "type": "sdp_offer", "session": "voice", "sdp": "v=0\r\n"})
    );
    // The field is mandatory: a version 2 frame is rejected.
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
    let stop = ClientMessage::StopShare {
        user_id: user(3),
        reason: ShareEnd::SourceClosed,
    };
    assert_eq!(
        serde_json::to_value(&stop).unwrap(),
        json!({"type": "stop_share", "user_id": 3, "reason": "source_closed"})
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
