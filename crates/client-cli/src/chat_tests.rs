//! Lines of `chat history` and `chat listen`: dates in UTC, and no link
//! preview (F383).

use disvoice_client_core::Welcome;
use disvoice_protocol::{BlockedIds, DirectPolicy, FileToken, Id, Nickname, Role};
use serde_json::json;

use super::*;
use crate::conversations::tests::{CHANNEL, chat_message, message, previewed, snapshot};

#[test]
fn timestamps_are_shown_in_utc() {
    assert_eq!(format_utc(Timestamp(0)), "1970-01-01 00:00");
    assert_eq!(format_utc(Timestamp(951_782_400_000)), "2000-02-29 00:00");
    assert_eq!(format_utc(Timestamp(1_795_804_200_000)), "2026-11-27 18:30");
}

fn state() -> ServerState {
    ServerState::from_welcome(&Welcome {
        user_id: Id::new(1).unwrap(),
        nickname: Nickname::new("lecteur").unwrap(),
        role: Role::Member,
        server: snapshot(),
        file_token: FileToken::from_bytes(Default::default()),
        direct_policy: DirectPolicy::default(),
        blocked: BlockedIds::new(Vec::new()).unwrap(),
    })
}

/// F383: a message with a preview is printed like the same message
/// without it, created, edited or read in the history.
#[test]
fn a_message_with_a_preview_prints_like_one_without() {
    let state = state();
    let plain: ChatMessage = serde_json::from_value(chat_message(CHANNEL)).unwrap();
    let with: ChatMessage = serde_json::from_value(previewed(CHANNEL)).unwrap();
    assert!(with.link_preview.is_some(), "the witness carries a preview");
    assert_eq!(describe(&with, &state), describe(&plain, &state));
    for kind in ["message_created", "message_edited"] {
        let plain = message(json!({"type": kind, "message": chat_message(CHANNEL)}));
        let with = message(json!({"type": kind, "message": previewed(CHANNEL)}));
        assert_eq!(
            chat_event(&with, &state),
            chat_event(&plain, &state),
            "{kind}"
        );
    }
}

/// F383: the events of a preview print nothing.
#[test]
fn the_events_of_a_preview_print_nothing() {
    let state = state();
    let frames = [
        json!({"type": "link_preview_added", "channel_id": CHANNEL, "message_id": 5,
            "preview": crate::conversations::tests::preview()}),
        json!({"type": "link_preview_removed", "channel_id": CHANNEL, "message_id": 5}),
        json!({"type": "link_preview_moderated", "channel_id": CHANNEL, "message_id": 5}),
        json!({"type": "link_preview_settings", "state": "enabled",
            "allowed_domains": [], "blocked_domains": []}),
    ];
    for frame in frames {
        assert_eq!(chat_event(&message(frame.clone()), &state), None, "{frame}");
    }
}

/// F539: the note of a playback is printed by its title.
#[test]
fn a_note_prints_its_title() {
    let mut note = chat_message(CHANNEL);
    for field in ["body", "attachments", "mention_spans"] {
        note.as_object_mut().unwrap().remove(field);
    }
    note["kind"] = json!("playback");
    note["media"] = json!("video");
    note["video_id"] = json!("dQw4w9WgXcQ");
    note["title"] = json!("Un titre");
    note["outcome"] = json!("played");
    let note: ChatMessage = serde_json::from_value(note).unwrap();
    let line = describe(&note, &state());
    assert!(line.ends_with(" plume : Un titre"), "{line}");
}
