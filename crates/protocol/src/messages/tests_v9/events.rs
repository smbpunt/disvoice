//! Messages of the server added by version 9.

use serde_json::{Value, json};

use super::{assert_server, channel, user};
use crate::*;

/// Hand-written group of two in channel 40, managed by member 1.
fn group_json() -> Value {
    json!({"channel_id": 40, "kind": "group", "name": "Raid", "manager": 1,
        "participants": [
            {"user_id": 1, "nickname": "alice", "avatar": "a1", "joined_at": 100, "seen": 9},
            {"user_id": 2, "nickname": "bob", "avatar": null, "joined_at": 150, "seen": null}],
        "state": "open", "created_at": 100, "activity_at": 300,
        "last_message": {"id": 9, "channel_id": 40, "author_id": 1, "author_nickname": "alice",
            "author_avatar": "a1", "author_role": 4, "body": "salut", "attachments": [], "mention_spans": [], "kind": "text",
            "created_at": 300, "edited_at": null,
            "mentions": {"kind": "users", "users": []}, "reply": null,
            "pin": "unpinned", "link_preview": null},
        "unread": {"channel_id": 40, "count": 1, "mentions": 0, "everyone_mentions": 0,
            "replies": 0}})
}

fn direct_json() -> Value {
    json!({"channel_id": 41, "kind": "direct", "name": null, "manager": null,
        "participants": [
            {"user_id": 1, "nickname": "alice", "avatar": null, "joined_at": 100, "seen": null},
            {"user_id": 3, "nickname": "carol", "avatar": null, "joined_at": 100, "seen": null}],
        "state": "read_only", "created_at": 100, "activity_at": 100, "last_message": null,
        "unread": {"channel_id": 41, "count": 0, "mentions": 0, "everyone_mentions": 0,
            "replies": 0}})
}

fn conversation(value: Value) -> Conversation {
    serde_json::from_value(value).unwrap()
}

#[test]
fn conversation_answers() {
    let group = conversation(group_json());
    assert_eq!(group.parts().participants.as_slice().len(), 2);
    assert_server(
        ServerMessage::Direct(DirectEvent::Conversation {
            request_id: RequestId(3),
            conversation: group.clone(),
        }),
        json!({"type": "conversation", "request_id": 3, "conversation": group_json()}),
    );
    let page = ConversationList::new(vec![group.clone(), conversation(direct_json())]).unwrap();
    assert_server(
        ServerMessage::Direct(DirectEvent::Conversations {
            request_id: RequestId(4),
            conversations: page,
            state: HistoryState::More,
        }),
        json!({"type": "conversations", "request_id": 4,
               "conversations": [group_json(), direct_json()], "state": "more"}),
    );
    assert_server(
        ServerMessage::Direct(DirectEvent::ConversationOpened {
            conversation: conversation(direct_json()),
        }),
        json!({"type": "conversation_opened", "conversation": direct_json()}),
    );
    assert_server(
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: channel(41),
        }),
        json!({"type": "conversation_closed", "channel_id": 41}),
    );
}

#[test]
fn conversation_updated_shape() {
    let frame = json!({"type": "conversation_updated", "channel_id": 40, "name": null,
        "manager": 2,
        "participants": [
            {"user_id": 2, "nickname": "bob", "avatar": null, "joined_at": 150, "seen": null}],
        "state": "open", "change": {"kind": "left", "user_id": 1}});
    let read: ServerMessage = serde_json::from_value(frame.clone()).unwrap();
    let ServerMessage::Direct(DirectEvent::ConversationUpdated(update)) = &read else {
        panic!("not a conversation_updated: {read:?}");
    };
    assert_eq!(update.parts().manager, Some(user(2)));
    assert_eq!(
        update.parts().change,
        ConversationChange::Left { user_id: user(1) }
    );
    assert_server(read.clone(), frame.clone());
    for field in ["name", "manager"] {
        let mut without = frame.clone();
        without.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ServerMessage>(without).is_err());
    }
    let mut outsider = frame.clone();
    outsider["manager"] = json!(9);
    assert!(serde_json::from_value::<ServerMessage>(outsider).is_err());
    let mut misfit = frame;
    misfit["change"] = json!({"kind": "state_changed"});
    assert!(serde_json::from_value::<ServerMessage>(misfit).is_err());
}

/// `conversations` frame of `count` direct messages, by decreasing activity.
fn conversations_frame(count: u64) -> Value {
    let page: Vec<Value> = (1..=count)
        .map(|index| {
            let mut entry = direct_json();
            entry["channel_id"] = json!(100 + index);
            entry["unread"]["channel_id"] = json!(100 + index);
            entry["activity_at"] = json!(1_000 - index);
            entry
        })
        .collect();
    json!({"type": "conversations", "request_id": 4, "conversations": page, "state": "complete"})
}

#[test]
fn conversations_frames_hold_fifty() {
    assert!(serde_json::from_value::<ServerMessage>(conversations_frame(50)).is_ok());
    assert!(serde_json::from_value::<ServerMessage>(conversations_frame(51)).is_err());
}

#[test]
fn invalid_conversations_make_the_frame_invalid() {
    let mut three = direct_json();
    three["participants"].as_array_mut().unwrap().push(
        json!({"user_id": 4, "nickname": "dan", "avatar": null, "joined_at": 100,
                     "seen": null}),
    );
    let mut unsorted = group_json();
    unsorted["participants"][1]["joined_at"] = json!(50);
    let mut shouted = group_json();
    shouted["last_message"]["mentions"] = json!({"kind": "everyone"});
    let mut counted = group_json();
    counted["unread"]["everyone_mentions"] = json!(1);
    for bad in [three, unsorted, shouted, counted] {
        let frame = json!({"type": "conversation_opened", "conversation": bad});
        assert!(serde_json::from_value::<ServerMessage>(frame).is_err());
    }
}

#[test]
fn typing_and_read_receipt() {
    assert_server(
        ServerMessage::Direct(DirectEvent::Typing {
            channel_id: channel(41),
            user_id: user(3),
        }),
        json!({"type": "typing", "channel_id": 41, "user_id": 3}),
    );
    assert_server(
        ServerMessage::Direct(DirectEvent::ReadReceipt {
            channel_id: channel(41),
            user_id: user(3),
            message_id: MessageId::new(12).unwrap(),
        }),
        json!({"type": "read_receipt", "channel_id": 41, "user_id": 3, "message_id": 12}),
    );
}

#[test]
fn blocked_users_and_members() {
    assert_server(
        ServerMessage::Direct(DirectEvent::BlockedUsers {
            request_id: RequestId(5),
            users: BlockedUsers::new(vec![BlockedUser {
                user_id: user(3),
                nickname: Nickname::new("carol").unwrap(),
                avatar: Some(AvatarId::new("c3").unwrap()),
            }])
            .unwrap(),
        }),
        json!({"type": "blocked_users", "request_id": 5,
               "users": [{"user_id": 3, "nickname": "carol", "avatar": "c3"}]}),
    );
    assert_server(
        ServerMessage::Direct(DirectEvent::Members {
            request_id: RequestId(6),
            members: MemberMatches::new(vec![MemberMatch {
                user_id: user(3),
                nickname: Nickname::new("carol").unwrap(),
                avatar: None,
                direct: DirectAvailability::Refused,
            }])
            .unwrap(),
        }),
        json!({"type": "members", "request_id": 6,
               "members": [{"user_id": 3, "nickname": "carol", "avatar": null,
                            "direct": "refused"}]}),
    );
    let users: Vec<Value> = (1..=101)
        .map(|id| json!({"user_id": id, "nickname": format!("m{id}"), "avatar": null}))
        .collect();
    let frame = json!({"type": "blocked_users", "request_id": 5, "users": users});
    assert!(serde_json::from_value::<ServerMessage>(frame).is_err());
    let members = |count: u64| {
        let found: Vec<Value> = (1..=count)
            .map(|id| {
                json!({"user_id": id, "nickname": format!("m{id}"), "avatar": null,
                             "direct": "available"})
            })
            .collect();
        json!({"type": "members", "request_id": 6, "members": found})
    };
    assert!(serde_json::from_value::<ServerMessage>(members(25)).is_ok());
    assert!(serde_json::from_value::<ServerMessage>(members(26)).is_err());
}

#[test]
fn server_photo_and_features() {
    for (photo, value) in [(Some("p1"), json!("p1")), (None, Value::Null)] {
        assert_server(
            ServerMessage::Direct(DirectEvent::ServerPhotoChanged {
                photo: photo.map(|id| AvatarId::new(id).unwrap()),
            }),
            json!({"type": "server_photo_changed", "photo": value}),
        );
    }
    let absent = json!({"type": "server_photo_changed"});
    assert!(serde_json::from_value::<ServerMessage>(absent).is_err());
    assert_server(
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
            features: ServerFeatures {
                playback: FeatureState::Enabled,
                music: FeatureState::Disabled,
                direct_messages: FeatureState::Disabled,
                groups: FeatureState::Enabled,
                server_photo: FeatureState::Disabled,
                link_previews: FeatureState::Enabled,
            },
        }),
        json!({"type": "server_features_changed", "features": {
            "direct_messages": "disabled", "groups": "enabled", "server_photo": "disabled",
            "link_previews": "enabled", "playback": "enabled", "music": "disabled"}}),
    );
}
