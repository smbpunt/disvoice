//! JSON shape of the version 5 messages that only went through the round
//! trip: each frame is compared to a hand-written JSON based on
//! `docs/PROTOCOL.md` (field names, variants).

use serde_json::{Value, json};

use super::{channel, emoji, frame, message, message_id};
use crate::*;

/// `message(body, reply)` of `tests_v5`, as hand-written JSON.
fn message_json(body: &str, reply: Value) -> Value {
    json!({"id": 9, "channel_id": 2, "author_id": 1, "author_nickname": "alice",
           "author_avatar": null, "author_role": 4, "body": body, "attachments": [], "mention_spans": [], "kind": "text",
           "created_at": 0, "edited_at": null,
           "mentions": {"kind": "users", "users": []}, "reply": reply,
           "pin": "pinned", "link_preview": null})
}

fn server(message: &ServerMessage) -> Value {
    serde_json::to_value(message).unwrap()
}

#[test]
fn reaction_requests_shapes() {
    use ClientMessage::*;
    let (message_id, emoji) = (message_id(9), emoji("👍🏽"));
    let cases = [
        (RemoveReaction { message_id, emoji }, "remove_reaction"),
        (ClearReaction { message_id, emoji }, "clear_reaction"),
        (FetchReactors { message_id, emoji }, "fetch_reactors"),
    ];
    for (message, kind) in cases {
        assert_eq!(
            frame(message),
            json!({"request_id": 1, "type": kind, "message_id": 9, "emoji": "👍🏽"})
        );
    }
}

#[test]
fn pin_requests_shapes() {
    let message_id = message_id(9);
    assert_eq!(
        frame(ClientMessage::PinMessage { message_id }),
        json!({"request_id": 1, "type": "pin_message", "message_id": 9})
    );
    assert_eq!(
        frame(ClientMessage::UnpinMessage { message_id }),
        json!({"request_id": 1, "type": "unpin_message", "message_id": 9})
    );
    for (before, expected) in [(Some(message_id), json!(9)), (None, json!(null))] {
        let fetch = ClientMessage::FetchPins {
            channel_id: channel(2),
            before,
        };
        assert_eq!(
            frame(fetch),
            json!({"request_id": 1, "type": "fetch_pins", "channel_id": 2, "before": expected})
        );
    }
}

#[test]
fn search_scope_server_shape() {
    let search = ClientMessage::SearchMessages {
        scope: SearchScope::Server,
        query: SearchQuery::new("mot").unwrap(),
        before: Some(message_id(9)),
    };
    assert_eq!(
        frame(search),
        json!({"request_id": 1, "type": "search_messages", "scope": {"kind": "server"},
               "query": "mot", "before": 9})
    );
}

#[test]
fn reaction_and_pin_broadcasts_shapes() {
    let (channel_id, message_id) = (channel(2), message_id(9));
    let cleared = ServerMessage::ReactionCleared {
        channel_id,
        message_id,
        emoji: emoji("🎉"),
    };
    assert_eq!(
        server(&cleared),
        json!({"type": "reaction_cleared", "channel_id": 2, "message_id": 9, "emoji": "🎉"})
    );
    let pinned = ServerMessage::MessagePinned {
        channel_id,
        message_id,
    };
    assert_eq!(
        server(&pinned),
        json!({"type": "message_pinned", "channel_id": 2, "message_id": 9})
    );
    let unpinned = ServerMessage::MessageUnpinned {
        channel_id,
        message_id,
    };
    assert_eq!(
        server(&unpinned),
        json!({"type": "message_unpinned", "channel_id": 2, "message_id": 9})
    );
}

#[test]
fn pins_and_search_results_shapes() {
    let pins = ServerMessage::Pins {
        channel_id: channel(2),
        messages: vec![message("épinglé", None)],
        state: HistoryState::More,
    };
    assert_eq!(
        server(&pins),
        json!({"type": "pins", "channel_id": 2,
               "messages": [message_json("épinglé", json!(null))], "state": "more"})
    );
    let found = ServerMessage::SearchResults {
        messages: vec![message("trouvé", Some(Reply::Unavailable))],
        state: HistoryState::Complete,
    };
    let unavailable = json!({"state": "unavailable"});
    assert_eq!(
        server(&found),
        json!({"type": "search_results",
               "messages": [message_json("trouvé", unavailable)], "state": "complete"})
    );
}

#[test]
fn channel_info_carries_formatting() {
    let info = ChannelInfo {
        id: channel(2),
        category_id: None,
        name: ChannelName::new("général").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::SinceJoin,
        audience: ChannelAudience::Everyone,
        formatting: ChannelFormatting::Disabled,
        files: FilePolicy::Everyone,
        keep_files: Retention::Forever,
        keep_messages: Retention::Days7,
    };
    assert_eq!(
        serde_json::to_value(&info).unwrap(),
        json!({"id": 2, "category_id": null, "name": "général", "kind": {"type": "text"},
               "position": 0, "history": "since_join", "audience": "everyone",
               "formatting": "disabled", "files": "everyone", "keep_files": "forever",
               "keep_messages": "days_7"})
    );
    let enabled = ChannelInfo {
        formatting: ChannelFormatting::Enabled,
        ..info
    };
    assert_eq!(
        serde_json::to_value(&enabled).unwrap()["formatting"],
        json!("enabled")
    );
}
