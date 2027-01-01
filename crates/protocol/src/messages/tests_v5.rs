//! Exact shape of the frames added or modified by version 5 (V1.5).

use serde_json::{Value, json};

use crate::*;

mod shapes;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

fn frame(message: ClientMessage) -> Value {
    serde_json::to_value(ClientFrame {
        request_id: RequestId(1),
        message,
    })
    .unwrap()
}

fn message(body: &str, reply: Option<Reply>) -> ChatMessage {
    ChatMessage {
        id: message_id(9),
        channel_id: channel(2),
        author_id: user(1),
        author_nickname: Nickname::new("alice").unwrap(),
        author_avatar: None,
        author_role: RoleId::new(4).unwrap(),
        content: MessageContent::text(MessageBody::new(body).unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: MentionSet::none(),
        reply,
        pin: PinState::Pinned,
        link_preview: None,
    }
}

fn available(body: &str) -> Reply {
    Reply::Available {
        message_id: message_id(4),
        author_id: user(3),
        author_nickname: Nickname::new("bob").unwrap(),
        content: QuotedContent::text(MessageBody::new(body).unwrap()),
    }
}

#[test]
fn version_5_constants() {
    assert_eq!(MAX_PAGE_BYTES, 48 * 1024);
    assert_eq!(
        (MAX_REACTION_EMOJIS, MAX_PINS_PER_CHANNEL, SEARCH_PAGE_SIZE),
        (5, 50, 25)
    );
    assert_eq!((MAX_REACTORS, MAX_SEARCH_CHARS), (50, 100));
}

#[test]
fn channel_formatting_shape() {
    let set = ClientMessage::Settings(SettingsRequest::SetSetting {
        scope: SettingsScope::Channel {
            channel_id: channel(2),
        },
        value: SettingValue::Formatting {
            formatting: ChannelFormatting::Disabled,
        },
        confirmed: None,
    });
    assert_eq!(
        frame(set),
        json!({"request_id": 1, "type": "set_setting",
               "scope": {"kind": "channel", "channel_id": 2},
               "setting": "formatting", "formatting": "disabled", "confirmed": null})
    );
    assert_eq!(ChannelFormatting::default(), ChannelFormatting::Enabled);
    let unknown = json!({"request_id": 1, "type": "set_setting",
                         "scope": {"kind": "channel", "channel_id": 2},
                         "setting": "formatting", "formatting": "markdown", "confirmed": null});
    assert!(serde_json::from_value::<ClientFrame>(unknown).is_err());
}

#[test]
fn history_anchor_shapes() {
    let anchors = [
        (HistoryAnchor::Latest, json!({"kind": "latest"})),
        (
            HistoryAnchor::Before {
                message_id: message_id(7),
            },
            json!({"kind": "before", "message_id": 7}),
        ),
        (
            HistoryAnchor::After {
                message_id: message_id(7),
            },
            json!({"kind": "after", "message_id": 7}),
        ),
        (
            HistoryAnchor::Around {
                message_id: message_id(7),
            },
            json!({"kind": "around", "message_id": 7}),
        ),
    ];
    for (anchor, expected) in anchors {
        let fetch = ClientMessage::FetchHistory {
            channel_id: channel(2),
            anchor,
        };
        assert_eq!(
            frame(fetch),
            json!({"request_id": 1, "type": "fetch_history", "channel_id": 2, "anchor": expected})
        );
    }
    // The version 4 form (`before`) is rejected.
    let old = json!({"request_id": 1, "type": "fetch_history", "channel_id": 2, "before": null});
    assert!(serde_json::from_value::<ClientFrame>(old).is_err());
    // Upward pagination, as in version 4.
    assert_eq!(HistoryAnchor::older_than(None), HistoryAnchor::Latest);
    assert_eq!(
        HistoryAnchor::older_than(Some(message_id(7))),
        HistoryAnchor::Before {
            message_id: message_id(7)
        }
    );
}

#[test]
fn history_page_shape() {
    let page = ServerMessage::History(History {
        channel_id: channel(2),
        messages: Vec::new(),
        older: HistoryState::More,
        newer: HistoryState::Complete,
        reactions: vec![MessageReaction {
            message_id: message_id(9),
            emoji: emoji("👍"),
            count: ReactionCount(2),
            own: OwnReaction::Reacted,
        }],
        pins: PinnedMessages::default(),
    });
    assert_eq!(
        serde_json::to_value(&page).unwrap(),
        json!({"type": "history", "channel_id": 2, "messages": [], "older": "more",
               "newer": "complete", "pins": [],
               "reactions": [{"message_id": 9, "emoji": "👍", "count": 2, "own": "reacted"}]})
    );
}

#[test]
fn chat_message_carries_reply_and_pin() {
    let value = serde_json::to_value(message("oui", Some(available("question ?")))).unwrap();
    assert_eq!(
        value["reply"],
        json!({"state": "available", "message_id": 4, "author_id": 3,
               "author_nickname": "bob", "body": "question ?", "attachment": null,
               "mention_spans": [], "kind": "text"})
    );
    assert_eq!(value["pin"], json!("pinned"));
    let value = serde_json::to_value(message("oui", Some(Reply::Unavailable))).unwrap();
    assert_eq!(value["reply"], json!({"state": "unavailable"}));
    let value = serde_json::to_value(message("oui", None)).unwrap();
    assert_eq!(value["reply"], Value::Null);
}

#[test]
fn send_message_reply_to_may_be_omitted() {
    let omitted = json!({"request_id": 1, "type": "send_message", "channel_id": 2, "body": "a"});
    let frame: ClientFrame = serde_json::from_value(omitted).unwrap();
    assert!(matches!(
        frame.message,
        ClientMessage::SendMessage { reply_to: None, .. }
    ));
    let reply = ClientMessage::SendMessage {
        channel_id: channel(2),
        content: OutgoingContent::text(MessageBody::new("a").unwrap()),
        reply_to: Some(message_id(4)),
    };
    assert_eq!(serde_json::to_value(&reply).unwrap()["reply_to"], json!(4));
}

/// F205: only the exact form of an emoji of the table is accepted.
#[test]
fn reactions_validate_their_emoji() {
    let add = |text: &str| json!({"request_id": 1, "type": "add_reaction", "message_id": 9, "emoji": text});
    assert!(serde_json::from_value::<ClientFrame>(add("👍")).is_ok());
    assert!(serde_json::from_value::<ClientFrame>(add("\u{2764}\u{fe0f}")).is_ok());
    for refused in ["a", "👍👍", "\u{2764}", ""] {
        assert!(
            serde_json::from_value::<ClientFrame>(add(refused)).is_err(),
            "{refused:?} accepted"
        );
    }
}

#[test]
fn reaction_messages_shapes() {
    let changed = ServerMessage::ReactionChanged {
        channel_id: channel(2),
        message_id: message_id(9),
        emoji: emoji("🎉"),
        user_id: user(3),
        change: ReactionChange::Removed,
        count: ReactionCount(0),
    };
    assert_eq!(
        serde_json::to_value(&changed).unwrap(),
        json!({"type": "reaction_changed", "channel_id": 2, "message_id": 9, "emoji": "🎉",
               "user_id": 3, "change": "removed", "count": 0})
    );
    let reactors = ServerMessage::Reactors {
        message_id: message_id(9),
        emoji: emoji("🎉"),
        users: vec![Reactor {
            user_id: user(3),
            nickname: Nickname::new("bob").unwrap(),
        }],
        total: ReactionCount(51),
    };
    assert_eq!(
        serde_json::to_value(&reactors).unwrap(),
        json!({"type": "reactors", "message_id": 9, "emoji": "🎉",
               "users": [{"user_id": 3, "nickname": "bob"}], "total": 51})
    );
}

#[test]
fn search_shapes() {
    let search = ClientMessage::SearchMessages {
        scope: SearchScope::Channel {
            channel_id: channel(2),
        },
        query: SearchQuery::new("café").unwrap(),
        before: None,
    };
    assert_eq!(
        frame(search),
        json!({"request_id": 1, "type": "search_messages",
               "scope": {"kind": "channel", "channel_id": 2}, "query": "café", "before": null})
    );
    let long = "x".repeat(MAX_SEARCH_CHARS + 1);
    let refused = json!({"request_id": 1, "type": "search_messages",
                         "scope": {"kind": "server"}, "query": long, "before": null});
    assert!(serde_json::from_value::<ClientFrame>(refused).is_err());
}

#[test]
fn new_error_codes_shapes() {
    for (code, text) in [
        (ErrorCode::ReactionLimitReached, "reaction_limit_reached"),
        (ErrorCode::PinLimitReached, "pin_limit_reached"),
    ] {
        let error = ServerMessage::Error {
            request_id: Some(RequestId(2)),
            error: code,
        };
        assert_eq!(
            serde_json::to_value(&error).unwrap()["error"],
            json!({"code": text})
        );
    }
}

fn new_client_messages() -> Vec<ClientMessage> {
    use ClientMessage::*;
    let (message_id, emoji) = (message_id(9), emoji("👍🏽"));
    vec![
        AddReaction { message_id, emoji },
        RemoveReaction { message_id, emoji },
        ClearReaction { message_id, emoji },
        FetchReactors { message_id, emoji },
        PinMessage { message_id },
        UnpinMessage { message_id },
        FetchPins {
            channel_id: channel(2),
            before: Some(message_id),
        },
        SearchMessages {
            scope: SearchScope::Server,
            query: SearchQuery::new("mot").unwrap(),
            before: None,
        },
    ]
}

fn new_server_messages() -> Vec<ServerMessage> {
    use ServerMessage::*;
    let (channel_id, message_id) = (channel(2), message_id(9));
    vec![
        ReactionCleared {
            channel_id,
            message_id,
            emoji: emoji("🎉"),
        },
        MessagePinned {
            channel_id,
            message_id,
        },
        MessageUnpinned {
            channel_id,
            message_id,
        },
        Pins {
            channel_id,
            messages: vec![message("épinglé", None)],
            state: HistoryState::More,
        },
        SearchResults {
            messages: vec![message("trouvé", Some(Reply::Unavailable))],
            state: HistoryState::Complete,
        },
    ]
}

#[test]
fn new_messages_round_trip() {
    for message in new_client_messages() {
        let json = serde_json::to_string(&message).unwrap();
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, message, "round trip of {json}");
    }
    for message in new_server_messages() {
        let json = serde_json::to_string(&message).unwrap();
        let back: ServerMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(back, message, "round trip of {json}");
    }
}

/// "A message with the text it quotes always fits in a 64 KiB frame": two
/// texts of 2,000 characters of 4 bytes.
#[test]
fn largest_reply_fits_in_a_frame() {
    let longest = "😀".repeat(MAX_MESSAGE_CHARS);
    let created = ServerMessage::MessageCreated {
        message: message(&longest, Some(available(&longest))),
    };
    let json = serde_json::to_string(&created).unwrap();
    assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
}
