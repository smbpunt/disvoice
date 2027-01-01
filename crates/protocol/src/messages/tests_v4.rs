//! Exact shape of the frames added or modified by version 4 (V1.3).

use serde_json::{Value, json};

use crate::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

#[test]
fn join_voice_carries_self_voice() {
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: ClientMessage::JoinVoice {
            channel_id: channel(2),
            self_voice: SelfVoice::Deafened,
        },
    };
    assert_eq!(
        serde_json::to_value(&frame).unwrap(),
        json!({"request_id": 1, "type": "join_voice", "channel_id": 2, "self_voice": "deafened"})
    );
    // The field is mandatory: a version 3 frame is rejected.
    let old = json!({"request_id": 1, "type": "join_voice", "channel_id": 2});
    assert!(serde_json::from_value::<ClientFrame>(old).is_err());
}

#[test]
fn self_voice_messages_shapes() {
    let set = ClientMessage::SetSelfVoice {
        state: SelfVoice::Muted,
    };
    assert_eq!(
        serde_json::to_value(&set).unwrap(),
        json!({"type": "set_self_voice", "state": "muted"})
    );
    let changed = ServerMessage::SelfVoiceChanged {
        user_id: user(3),
        channel_id: channel(2),
        state: SelfVoice::Open,
    };
    assert_eq!(
        serde_json::to_value(&changed).unwrap(),
        json!({"type": "self_voice_changed", "user_id": 3, "channel_id": 2, "state": "open"})
    );
    // "Headset off, microphone open" does not exist.
    let unknown = json!({"type": "set_self_voice", "state": "deaf_only"});
    assert!(serde_json::from_value::<ClientMessage>(unknown).is_err());
}

#[test]
fn presence_carries_reasons() {
    let joined = ServerMessage::VoiceJoined {
        user_id: user(3),
        channel_id: channel(2),
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Muted,
        speech: crate::SpeechRight::Allowed,
        reason: VoiceJoinReason::Moved,
    };
    assert_eq!(
        serde_json::to_value(&joined).unwrap(),
        json!({"type": "voice_joined", "user_id": 3, "channel_id": 2,
               "server_mute": "unmuted", "self_voice": "muted",
               "speech": "allowed", "reason": "moved"})
    );
    let reasons = [
        (VoiceLeaveReason::Left, "left"),
        (VoiceLeaveReason::Moved, "moved"),
        (VoiceLeaveReason::Removed, "removed"),
        (VoiceLeaveReason::Kicked, "kicked"),
        (VoiceLeaveReason::Banned, "banned"),
        (VoiceLeaveReason::Restricted, "restricted"),
        (VoiceLeaveReason::Disconnected, "disconnected"),
        (VoiceLeaveReason::Deleted, "deleted"),
    ];
    for (reason, text) in reasons {
        let left = ServerMessage::VoiceLeft {
            user_id: user(3),
            channel_id: channel(2),
            reason,
        };
        let value: Value = serde_json::to_value(&left).unwrap();
        assert_eq!(
            value,
            json!({"type": "voice_left", "user_id": 3, "channel_id": 2, "reason": text})
        );
    }
}

#[test]
fn voice_state_carries_self_voice() {
    let state = VoiceState {
        user_id: user(3),
        channel_id: channel(2),
        server_mute: ServerMute::Muted,
        self_voice: SelfVoice::Open,
        speech: crate::SpeechRight::Allowed,
    };
    assert_eq!(
        serde_json::to_value(state).unwrap(),
        json!({"user_id": 3, "channel_id": 2, "server_mute": "muted", "self_voice": "open",
               "speech": "allowed"})
    );
}

#[test]
fn unread_counts_both_mentions_apart() {
    let unread = UnreadCount {
        channel_id: channel(2),
        count: 5,
        mentions: 2,
        everyone_mentions: 1,
        replies: 0,
    };
    // Version 5: `replies` is added to the two counters of version 4.
    assert_eq!(
        serde_json::to_value(unread).unwrap(),
        json!({"channel_id": 2, "count": 5, "mentions": 2, "everyone_mentions": 1, "replies": 0})
    );
}

/// Version 4 is superseded (by version 5 in V1.5, then 6 in V1.6): client
/// and server are updated together.
#[test]
fn version_four_is_superseded() {
    const { assert!(PROTOCOL_VERSION > 4) };
}
