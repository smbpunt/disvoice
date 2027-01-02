//! Version 18: reading what a newer side sends (F622, F623).

use serde_json::{Value, json};

use super::tests::{all_client_messages, all_server_messages};
use crate::*;

/// A word of no version.
const NEWER: &str = "from_the_future";

/// Each text of this value, as a JSON pointer.
fn texts(value: &Value, at: String, found: &mut Vec<String>) {
    match value {
        Value::String(_) => found.push(at),
        Value::Array(items) => {
            for (rank, item) in items.iter().enumerate() {
                texts(item, format!("{at}/{rank}"), found);
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                texts(field, format!("{at}/{name}"), found);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Read by a client of this version.
fn read(frame: &Value) -> Result<Option<ServerMessage>, Malformed> {
    MessageReader::default().read_server_message(&frame.to_string())
}

fn read_back(frame: &Value) -> Value {
    serde_json::to_value(read(frame).unwrap().unwrap()).unwrap()
}

/// The state of `welcome` and `view_refreshed`, changed by `change`.
fn state(change: impl FnOnce(&mut Value)) -> Value {
    let mut frame = all_server_messages()
        .iter()
        .map(|message| serde_json::to_value(message).unwrap())
        .find(|frame| frame["type"] == "view_refreshed")
        .unwrap();
    change(&mut frame["server"]);
    frame
}

#[test]
fn constants_of_version_eighteen() {
    assert_eq!((PROTOCOL_VERSION, OLDEST_PROTOCOL_VERSION), (18, 18));
}

/// F622: a type, a field and a value of a newer server.
#[test]
fn what_a_newer_server_adds_is_read() {
    let unknown = json!({"type": NEWER, "channel_id": {"deep": [1]}});
    assert_eq!(read(&unknown).unwrap(), None);
    let left = |reason: &str| json!({"type": "voice_left", "user_id": 4, "channel_id": 2, "reason": reason});
    let mut with_field = left("left");
    with_field["added"] = json!({"since": 19});
    assert_eq!(read_back(&with_field), left("left"));
    let Some(ServerMessage::VoiceLeft { reason, .. }) = read(&left(NEWER)).unwrap() else {
        panic!("not read");
    };
    assert_eq!(reason, VoiceLeaveReason::Unknown);
    let error = json!({"type": "error", "request_id": 3, "error": {"code": NEWER, "limit": 5}});
    let expected = ServerMessage::Error {
        request_id: Some(RequestId(3)),
        error: ErrorCode::Unknown,
    };
    assert_eq!(read(&error).unwrap(), Some(expected));
}

/// F622: a known type that cannot be read still closes the connection, and
/// so does what has no type.
#[test]
fn a_malformed_message_is_not_an_unknown_one() {
    for (frame, said) in [
        (json!({"type": "voice_left", "user_id": 4}), "voice_left"),
        (json!({"type": "typing", "channel_id": "x"}), "typing"),
        (
            json!({"type": "playback_changed", "media": "music"}),
            "playback_changed",
        ),
        (
            json!({"type": "playback_changed", "media": 3}),
            "playback_changed",
        ),
        (json!({"type": 7}), "none"),
        (json!({"user_id": 4}), "none"),
        (json!([{"type": NEWER}]), "none"),
    ] {
        let error = read(&frame).unwrap_err().to_string();
        assert!(error.contains(&format!("type {said}:")), "{frame}: {error}");
    }
    let cut = r#"{"type": "from_the_future""#;
    assert!(MessageReader::default().read_server_message(cut).is_err());
}

/// F622: nothing to do for a message about something unknown.
#[test]
fn a_message_about_something_unknown_is_ignored() {
    for frame in [
        json!({"type": "playback_changed", "channel_id": 2, "media": NEWER, "current": null}),
        json!({"type": "playback_queue_changed", "channel_id": 2, "media": NEWER}),
        json!({"type": "reaction_changed", "channel_id": 2, "message_id": 1, "emoji": "\u{F0000}"}),
        json!({"type": "sdp_offer", "session": NEWER, "sdp": "v=0"}),
        json!({"type": "conversation_opened", "conversation": {"kind": NEWER}}),
        json!({"type": "link_preview_added", "preview": {"content": {"kind": NEWER}}}),
    ] {
        assert_eq!(read(&frame).unwrap(), None, "{frame}");
    }
}

/// F622: the state survives rights, actions and elements of a newer server,
/// and none of them is ever a permission.
#[test]
fn a_state_with_unknown_rights_and_elements_is_read() {
    let access = |rights: Value| json!({"kind": "member", "rights": rights, "may_give": []});
    let known = state(|server| {
        server["roles"]["access"] = access(json!(["see_members"]));
        server["channels"][0]["can"] = json!(1);
    });
    let newer = state(|server| {
        server["roles"]["access"] = access(json!([NEWER, "see_members"]));
        server["channels"][0]["can"] = json!(1 | 1 << 10 | 1_u64 << 40);
        let mut forum = server["channels"][0].clone();
        forum["kind"] = json!({"type": NEWER, "threads": 4});
        server["channels"].as_array_mut().unwrap().push(forum);
        server["playbacks"] = json!([{"channel_id": 2, "media": NEWER}]);
        server["users"][0]["standing"]["protections"] = json!([NEWER]);
    });
    assert_eq!(read_back(&newer), known);
    // An access of a newer kind gives no right at all.
    let unknown = state(|server| server["roles"]["access"] = json!({"kind": NEWER}));
    let Some(ServerMessage::ViewRefreshed { server }) = read(&unknown).unwrap() else {
        panic!("not a state");
    };
    assert_eq!(server.roles.access, Access::Unknown);
    // A malformed element is not an unknown one.
    let malformed = state(|server| server["roles"]["access"] = access(json!([4])));
    assert!(read(&malformed).is_err());
    let malformed = state(|server| server["channels"][0]["name"] = json!(""));
    assert!(read(&malformed).is_err());
}

/// F622: more own settings than this version has are only a number to show.
#[test]
fn a_channel_can_have_more_own_settings() {
    let more = state(|server| server["channels"][0]["own_settings"] = json!(16));
    assert_eq!(read_back(&more), more);
}

/// F622: a file of an unknown kind is one to download.
#[test]
fn a_file_of_an_unknown_kind_is_any_file() {
    let file = |kind: Value| json!({"id": 3, "name": "a.bin", "size": 9, "kind": kind});
    let picture = json!({"type": "image", "format": NEWER, "width": 1, "height": 1,
                         "thumbnail": null});
    for kind in [json!({"type": NEWER}), picture] {
        let read = serde_json::from_value::<Attachment>(file(kind)).unwrap();
        assert_eq!(read.kind, FileKind::File);
    }
    let malformed = json!({"type": "image", "format": "png"});
    assert!(serde_json::from_value::<Attachment>(file(malformed)).is_err());
}

/// F622: a message keeps its text when its preview shows something unknown.
#[test]
fn a_preview_of_an_unknown_kind_is_left_out() {
    let mut frame = all_server_messages()
        .iter()
        .map(|message| serde_json::to_value(message).unwrap())
        .find(|frame| frame["type"] == "message_created")
        .unwrap();
    frame["message"]["link_preview"] = Value::Null;
    let without = frame.clone();
    frame["message"]["link_preview"] = json!({"url": "x", "content": {"kind": NEWER}});
    assert_eq!(read_back(&frame), without);
    frame["message"]["link_preview"] = json!({"url": "x", "content": {"kind": "page"}});
    assert!(read(&frame).is_err());
}

/// F622: words of the state that no version can add to, because a client
/// must know what they mean: a new one is a new field. A word that joins
/// this list does it on purpose.
#[test]
fn few_words_of_a_server_are_closed() {
    let mut closed = std::collections::BTreeSet::new();
    for message in all_server_messages() {
        let frame = serde_json::to_value(message).unwrap();
        let mut found = Vec::new();
        texts(&frame, String::new(), &mut found);
        for at in found {
            let mut newer = frame.clone();
            *newer.pointer_mut(&at).unwrap() = json!(NEWER);
            if read(&newer).is_err() {
                closed.insert(at.rsplit('/').next().unwrap().to_owned());
            }
        }
    }
    let identifiers = ["challenge", "file_token", "revision", "theme"];
    let two_states = [
        "audio",
        "direct_messages",
        "formatting",
        "gif_library",
        "groups",
        "link_previews",
        "links",
        "music",
        "newer",
        "older",
        "photos",
        "pin",
        "playback",
        "server_mute",
        "server_photo",
        "speech",
        "state",
        "taglines",
    ];
    let expiry = ["kind"];
    let expected = identifiers.into_iter().chain(two_states).chain(expiry);
    assert_eq!(closed, expected.map(str::to_owned).collect());
}

/// F622: whatever a client sends, a value is either refused or kept as it
/// is: none is read as unknown, nor left out.
#[test]
fn a_value_of_a_client_is_never_read_as_unknown() {
    for message in all_client_messages() {
        let frame = serde_json::to_value(&message).unwrap();
        let mut found = Vec::new();
        texts(&frame, String::new(), &mut found);
        for at in found {
            let mut newer = frame.clone();
            *newer.pointer_mut(&at).unwrap() = json!(NEWER);
            if let Ok(read) = serde_json::from_value::<ClientMessage>(newer.clone()) {
                assert_eq!(serde_json::to_value(read).unwrap(), newer, "{at}");
            }
        }
    }
}

/// F622: each type with an `Unknown` variant that a client can send, refused
/// in its request and in the whole frame.
#[test]
fn unknown_values_of_a_client_are_refused() {
    for frame in [
        json!({"type": "set_self_voice", "state": NEWER}),
        json!({"type": "join_voice", "channel_id": 2, "self_voice": NEWER}),
        json!({"type": "set_status", "status": NEWER}),
        json!({"type": "set_direct_policy", "policy": NEWER}),
        json!({"type": NEWER}),
    ] {
        assert!(
            serde_json::from_value::<ClientMessage>(frame.clone()).is_err(),
            "{frame}"
        );
        let mut numbered = frame;
        numbered["request_id"] = json!(1);
        assert!(serde_json::from_value::<ClientFrame>(numbered).is_err());
    }
    assert!(only_known(ErrorCode::Unknown).is_err());
    assert!(only_known(vec![Some(Access::Unknown)]).is_err());
    assert!(only_known(MessageContent::Unknown).is_err());
}

/// F623: what every version reads in every other one, whatever they add:
/// these three frames are frozen. A change that breaks this test is refused.
#[test]
fn the_first_frames_are_read_by_every_version() {
    let hello = json!({"type": "hello", "protocol_version": 4_000, "server_name": "s",
        "access": NEWER, "challenge": "05".repeat(32), "added": [1]});
    let Some(ServerMessage::Hello {
        protocol_version,
        access,
        ..
    }) = read(&hello).unwrap()
    else {
        panic!("not read");
    };
    assert_eq!((protocol_version, access), (4_000, ServerAccess::Unknown));

    let auth = json!({"request_id": 1, "type": "auth", "protocol_version": 4_000,
        "public_key": "01".repeat(32), "nickname": "alice", "password": null,
        "signature": "02".repeat(64), "status": "online", "added": {"a": 1}});
    let read_auth = serde_json::from_value::<ClientFrame>(auth).unwrap();
    let ClientMessage::Auth(request) = read_auth.message else {
        panic!("not an auth");
    };
    assert_eq!(request.protocol_version, 4_000);

    let refusal = json!({"type": "error", "request_id": 1, "added": 2,
        "error": {"code": "unsupported_version", "server_version": 4_000, "added": 3}});
    let expected = ServerMessage::Error {
        request_id: Some(RequestId(1)),
        error: ErrorCode::UnsupportedVersion {
            server_version: 4_000,
        },
    };
    assert_eq!(read(&refusal).unwrap(), Some(expected));
}
