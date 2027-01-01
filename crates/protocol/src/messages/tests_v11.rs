//! Frames added or modified by version 11 (V1.10, priority speaker): round
//! trip of each new message against a hand-written frame, attenuations that
//! must be refused, and a state absent from what goes to all those who see
//! the channel (F440).

use serde_json::{Value, json};

use crate::*;

fn percent(value: u32) -> PriorityAttenuation {
    PriorityAttenuation::from_percent(value).unwrap()
}

#[test]
fn constants_of_version_eleven() {
    assert_eq!(
        (
            MAX_PRIORITY_ATTENUATION_PERCENT,
            PRIORITY_ATTENUATION_STEP_PERCENT,
            DEFAULT_PRIORITY_ATTENUATION_PERCENT
        ),
        (100, 10, 70)
    );
}

/// The request gives this hand-written frame, and the frame reads back as
/// the request.
fn assert_client(message: PriorityRequest, expected: Value) {
    let message = ClientMessage::Priority(message);
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let read: ClientFrame = serde_json::from_value(expected).unwrap();
    assert_eq!(read.message, message);
}

/// Same for a message of the server.
fn assert_server(message: PriorityEvent, expected: Value) {
    let message = ServerMessage::Priority(message);
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    let read: ServerMessage = serde_json::from_value(expected).unwrap();
    assert_eq!(read, message);
}

fn snapshot_json() -> Value {
    json!({"name": "s", "access": "public", "roles": crate::types::tests_v17::roles_json(),
           "categories": [], "channels": [], "users": [],
           "voice_states": [{"user_id": 1, "channel_id": 4, "server_mute": "unmuted",
                             "self_voice": "open", "speech": "allowed"}],
           "unread": [], "shares": [], "webcams": [], "playbacks": [],
           "video_limits": VideoLimits::default(),
           "priority_attenuation_percent": 70,
           "file_limits": {"max_file_bytes": 10_485_760}, "gif_library": "enabled",
           "storage_alert": {"kind": "none"}, "member_count": 1,
           "profile_features": {"taglines": "enabled", "links": "enabled",
                                "photos": "enabled"},
           "photo": null, "theme": null,
           "features": {"direct_messages": "enabled", "groups": "enabled",
                        "server_photo": "enabled", "link_previews": "enabled",
                        "playback": "enabled", "music": "disabled"},
           "direct_peers": []})
}

fn refreshed(server: Value) -> Result<ServerMessage, serde_json::Error> {
    serde_json::from_value(json!({"type": "view_refreshed", "server": server}))
}

#[test]
fn requests() {
    for (state, word) in [
        (PriorityState::Priority, "priority"),
        (PriorityState::Normal, "normal"),
    ] {
        assert_client(
            PriorityRequest::SetPrioritySpeaker { state },
            json!({"request_id": 1, "type": "set_priority_speaker", "state": word}),
        );
    }
    assert_client(
        PriorityRequest::SetPriorityAttenuation {
            percent: percent(40),
        },
        json!({"request_id": 1, "type": "set_priority_attenuation", "percent": 40}),
    );
}

#[test]
fn events() {
    for (state, word) in [
        (PriorityState::Priority, "priority"),
        (PriorityState::Normal, "normal"),
    ] {
        assert_server(
            PriorityEvent::PrioritySpeakerChanged {
                user_id: UserId::new(2).unwrap(),
                channel_id: ChannelId::new(4).unwrap(),
                state,
            },
            json!({"type": "priority_speaker_changed", "user_id": 2, "channel_id": 4,
                   "state": word}),
        );
    }
    assert_server(
        PriorityEvent::PriorityAttenuationChanged {
            percent: percent(100),
        },
        json!({"type": "priority_attenuation_changed", "percent": 100}),
    );
}

/// F437: outside the eleven values, the whole frame is refused, in the
/// request, in the broadcast and in the snapshot.
#[test]
fn attenuations_out_of_the_eleven_values_are_refused() {
    let request = |percent: Value| {
        let frame = json!({"request_id": 1, "type": "set_priority_attenuation",
                           "percent": percent});
        serde_json::from_value::<ClientFrame>(frame)
    };
    let event = |percent: Value| {
        let frame = json!({"type": "priority_attenuation_changed", "percent": percent});
        serde_json::from_value::<ServerMessage>(frame)
    };
    let snapshot = |percent: Value| {
        let mut server = snapshot_json();
        server["priority_attenuation_percent"] = percent;
        refreshed(server)
    };
    for accepted in (0..=100).step_by(10) {
        assert!(request(json!(accepted)).is_ok(), "{accepted}");
        assert!(event(json!(accepted)).is_ok(), "{accepted}");
        assert!(snapshot(json!(accepted)).is_ok(), "{accepted}");
    }
    for refused in [json!(75), json!(110), json!(-10), json!("70"), Value::Null] {
        assert!(request(refused.clone()).is_err(), "{refused}");
        assert!(event(refused.clone()).is_err(), "{refused}");
        assert!(snapshot(refused.clone()).is_err(), "{refused}");
    }
}

#[test]
fn unknown_or_absent_states_are_refused() {
    for state in [json!("speaking"), json!(true), Value::Null] {
        let frame = json!({"request_id": 1, "type": "set_priority_speaker", "state": state});
        assert!(serde_json::from_value::<ClientFrame>(frame).is_err());
    }
    let absent = json!({"request_id": 1, "type": "set_priority_speaker"});
    assert!(serde_json::from_value::<ClientFrame>(absent).is_err());
    let nowhere = json!({"type": "priority_speaker_changed", "user_id": 2, "state": "normal"});
    assert!(serde_json::from_value::<ServerMessage>(nowhere).is_err());
}

#[test]
fn the_snapshot_carries_the_attenuation() {
    let read = refreshed(snapshot_json()).unwrap();
    let ServerMessage::ViewRefreshed { server } = &read else {
        panic!("not a snapshot: {read:?}");
    };
    assert_eq!(
        server.priority_attenuation_percent,
        PriorityAttenuation::DEFAULT
    );
    assert_eq!(serde_json::to_value(server).unwrap(), snapshot_json());
    let mut absent = snapshot_json();
    absent
        .as_object_mut()
        .unwrap()
        .remove("priority_attenuation_percent");
    assert!(refreshed(absent).is_err());
}

/// F440: what goes to all those who see the channel never says who speaks
/// with priority. The fields of the messages that describe a voice presence
/// are exactly these: a new one forces a look at F440.
#[test]
fn the_state_is_in_no_message_to_those_who_see_the_channel() {
    fn fields(value: &Value) -> Vec<&str> {
        let object = value.as_object().unwrap();
        let mut names: Vec<&str> = object.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }
    let user_id = UserId::new(2).unwrap();
    let channel_id = ChannelId::new(4).unwrap();
    let joined = serde_json::to_value(ServerMessage::VoiceJoined {
        user_id,
        channel_id,
        server_mute: ServerMute::Unmuted,
        self_voice: SelfVoice::Open,
        speech: crate::SpeechRight::Allowed,
        reason: VoiceJoinReason::Joined,
    })
    .unwrap();
    assert_eq!(
        fields(&joined),
        [
            "channel_id",
            "reason",
            "self_voice",
            "server_mute",
            "speech",
            "type",
            "user_id"
        ]
    );
    let speaking = serde_json::to_value(ServerMessage::SpeakingChanged {
        user_id,
        channel_id,
        state: SpeakingState::Speaking,
    })
    .unwrap();
    assert_eq!(
        fields(&speaking),
        ["channel_id", "state", "type", "user_id"]
    );
    assert_eq!(speaking["state"], "speaking");

    let read = refreshed(snapshot_json()).unwrap();
    let written = serde_json::to_value(&read).unwrap();
    let server = &written["server"];
    assert_eq!(
        fields(&server["voice_states"][0]),
        [
            "channel_id",
            "self_voice",
            "server_mute",
            "speech",
            "user_id"
        ]
    );
    let about_priority: Vec<&str> = fields(server)
        .into_iter()
        .filter(|name| name.contains("priority"))
        .collect();
    assert_eq!(about_priority, ["priority_attenuation_percent"]);
}
