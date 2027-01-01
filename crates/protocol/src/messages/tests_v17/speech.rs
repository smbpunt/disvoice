use serde_json::{Value, json};

use crate::*;

/// F605: who only listens is told at the arrival, in the snapshot and at each
/// change, apart from who is muted.
#[test]
fn the_right_to_speak_has_this_shape() {
    let (user_id, channel_id) = (UserId::new(3).unwrap(), ChannelId::new(2).unwrap());
    for (speech, name) in [
        (SpeechRight::Allowed, "allowed"),
        (SpeechRight::ListenOnly, "listen_only"),
    ] {
        let changed = ServerMessage::SpeechRightChanged {
            user_id,
            channel_id,
            state: speech,
        };
        let expected = json!({"type": "speech_right_changed", "user_id": 3, "channel_id": 2,
                              "state": name});
        assert_eq!(serde_json::to_value(&changed).unwrap(), expected);
        let read: ServerMessage = serde_json::from_value(expected).unwrap();
        assert_eq!(read, changed);

        let state = VoiceState {
            user_id,
            channel_id,
            server_mute: ServerMute::Unmuted,
            self_voice: SelfVoice::Open,
            speech,
        };
        let value = serde_json::to_value(state).unwrap();
        assert_eq!(value["speech"], name);
        assert_eq!(value["server_mute"], "unmuted");
    }
}

/// A presence that does not say it is refused: nobody is supposed to speak.
#[test]
fn a_presence_without_it_is_refused() {
    let without = json!({"user_id": 3, "channel_id": 2, "server_mute": "unmuted",
                         "self_voice": "open"});
    assert!(serde_json::from_value::<VoiceState>(without.clone()).is_err());
    let mut unknown = without;
    unknown["speech"] = Value::from("muted");
    assert!(serde_json::from_value::<VoiceState>(unknown).is_err());
}
