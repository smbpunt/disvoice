//! Frames added or modified by version 9 (V1.8): round trip of each new
//! message against a hand-written frame, and frames that must be refused.

use serde_json::{Value, json};

use crate::*;

mod events;
mod modified;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn read_client(frame: Value) -> Result<ClientFrame, serde_json::Error> {
    serde_json::from_value(frame)
}

/// The request gives this hand-written frame, and the frame reads back as
/// the request.
fn assert_client(message: DirectRequest, expected: Value) {
    let message = ClientMessage::Direct(message);
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&frame).unwrap(), expected);
    let read = read_client(expected).unwrap();
    assert_eq!(read.message, message);
}

/// Same for a message of the server.
fn assert_server(message: ServerMessage, expected: Value) {
    assert_eq!(serde_json::to_value(&message).unwrap(), expected);
    let read: ServerMessage = serde_json::from_value(expected).unwrap();
    assert_eq!(read, message);
}

#[test]
fn conversation_requests() {
    assert_client(
        DirectRequest::OpenDirect { user_id: user(7) },
        json!({"request_id": 1, "type": "open_direct", "user_id": 7}),
    );
    assert_client(
        DirectRequest::CreateGroup {
            user_ids: GroupInvitees::new(vec![user(2), user(3)]).unwrap(),
            name: Some(ConversationName::new("Raid").unwrap()),
        },
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3], "name": "Raid"}),
    );
    assert_client(
        DirectRequest::CreateGroup {
            user_ids: GroupInvitees::new(vec![user(2), user(3)]).unwrap(),
            name: None,
        },
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3], "name": null}),
    );
    assert_client(
        DirectRequest::AddParticipant {
            channel_id: channel(4),
            user_id: user(5),
        },
        json!({"request_id": 1, "type": "add_participant", "channel_id": 4, "user_id": 5}),
    );
    assert_client(
        DirectRequest::RemoveParticipant {
            channel_id: channel(4),
            user_id: user(5),
        },
        json!({"request_id": 1, "type": "remove_participant", "channel_id": 4, "user_id": 5}),
    );
    for (name, value) in [(Some("Raid"), json!("Raid")), (None, Value::Null)] {
        assert_client(
            DirectRequest::RenameConversation {
                channel_id: channel(4),
                name: name.map(|name| ConversationName::new(name).unwrap()),
            },
            json!({"request_id": 1, "type": "rename_conversation", "channel_id": 4,
                   "name": value}),
        );
    }
    assert_client(
        DirectRequest::LeaveConversation {
            channel_id: channel(4),
        },
        json!({"request_id": 1, "type": "leave_conversation", "channel_id": 4}),
    );
    assert_client(
        DirectRequest::HideConversation {
            channel_id: channel(4),
        },
        json!({"request_id": 1, "type": "hide_conversation", "channel_id": 4}),
    );
}

#[test]
fn fetch_conversations_and_typing_requests() {
    assert_client(
        DirectRequest::FetchConversations { before: None },
        json!({"request_id": 1, "type": "fetch_conversations", "before": null}),
    );
    assert_client(
        DirectRequest::FetchConversations {
            before: Some(ConversationCursor {
                activity_at: Timestamp(1_000),
                channel_id: channel(4),
            }),
        },
        json!({"request_id": 1, "type": "fetch_conversations",
               "before": {"activity_at": 1000, "channel_id": 4}}),
    );
    assert_client(
        DirectRequest::Typing {
            channel_id: channel(4),
        },
        json!({"request_id": 1, "type": "typing", "channel_id": 4}),
    );
}

#[test]
fn blocking_and_search_requests() {
    assert_client(
        DirectRequest::BlockUser { user_id: user(3) },
        json!({"request_id": 1, "type": "block_user", "user_id": 3}),
    );
    assert_client(
        DirectRequest::UnblockUser { user_id: user(3) },
        json!({"request_id": 1, "type": "unblock_user", "user_id": 3}),
    );
    assert_client(
        DirectRequest::FetchBlocked,
        json!({"request_id": 1, "type": "fetch_blocked"}),
    );
    for (policy, text) in [
        (DirectPolicy::Everyone, "everyone"),
        (DirectPolicy::Nobody, "nobody"),
    ] {
        assert_client(
            DirectRequest::SetDirectPolicy { policy },
            json!({"request_id": 1, "type": "set_direct_policy", "policy": text}),
        );
    }
    assert_client(
        DirectRequest::SearchMembers {
            query: MemberQuery::new("ali").unwrap(),
        },
        json!({"request_id": 1, "type": "search_members", "query": "ali"}),
    );
}

#[test]
fn server_photo_requests() {
    assert_client(
        DirectRequest::SetServerPhoto {
            upload_id: UploadId::new(6).unwrap(),
        },
        json!({"request_id": 1, "type": "set_server_photo", "upload_id": 6}),
    );
    assert_client(
        DirectRequest::RemoveServerPhoto,
        json!({"request_id": 1, "type": "remove_server_photo"}),
    );
}

/// The nullable fields of the requests must be present, and the bounded
/// ones are checked on reading.
#[test]
fn request_fields_are_required_and_bounded() {
    let refused = [
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3]}),
        json!({"request_id": 1, "type": "create_group", "user_ids": [2], "name": null}),
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 2], "name": null}),
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
               "name": null}),
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3], "name": ""}),
        json!({"request_id": 1, "type": "rename_conversation", "channel_id": 4}),
        json!({"request_id": 1, "type": "rename_conversation", "channel_id": 4,
               "name": "x".repeat(65)}),
        json!({"request_id": 1, "type": "fetch_conversations"}),
        json!({"request_id": 1, "type": "search_members", "query": ""}),
        json!({"request_id": 1, "type": "search_members", "query": "x".repeat(33)}),
        json!({"request_id": 1, "type": "set_direct_policy", "policy": "friends"}),
        json!({"request_id": 1, "type": "typing"}),
    ];
    for frame in refused {
        assert!(read_client(frame.clone()).is_err(), "{frame}");
    }
    let accepted = [
        json!({"request_id": 1, "type": "create_group", "user_ids": [2, 3, 4, 5, 6, 7, 8, 9, 10],
               "name": "x".repeat(64)}),
        json!({"request_id": 1, "type": "search_members", "query": "x".repeat(32)}),
    ];
    for frame in accepted {
        assert!(read_client(frame.clone()).is_ok(), "{frame}");
    }
}

fn error(error: ErrorCode) -> ServerMessage {
    ServerMessage::Error {
        request_id: Some(RequestId(2)),
        error,
    }
}

#[test]
fn new_error_codes_shapes() {
    for (code, text) in [
        (ErrorCode::DirectUnavailable, "direct_unavailable"),
        (ErrorCode::ConversationReadOnly, "conversation_read_only"),
        (
            ErrorCode::DirectMessagesDisabled,
            "direct_messages_disabled",
        ),
        (ErrorCode::GroupsDisabled, "groups_disabled"),
        (ErrorCode::ConversationFull, "conversation_full"),
        (
            ErrorCode::ConversationLimitReached,
            "conversation_limit_reached",
        ),
        (ErrorCode::BlockLimitReached, "block_limit_reached"),
        (ErrorCode::ServerPhotoDisabled, "server_photo_disabled"),
    ] {
        assert_server(
            error(code),
            json!({"type": "error", "request_id": 2, "error": {"code": text}}),
        );
    }
}
