//! Version 6 frames read from hand-written JSON: field and variant names
//! checked on reading, not only by a round trip, and limits checked on a
//! whole frame.

use serde_json::{Value, json};

use super::{assert_frame, channel, file_id, gif_id};
use crate::*;

fn read(value: Value) -> Result<ClientFrame, serde_json::Error> {
    serde_json::from_value(value)
}

fn files(request: FileRequest) -> ClientMessage {
    ClientMessage::Files(request)
}

fn actions() -> Vec<(CleanupAction, Value)> {
    vec![
        (
            CleanupAction::ChannelMessages {
                channel_id: channel(2),
            },
            json!({"kind": "channel_messages", "channel_id": 2}),
        ),
        (
            CleanupAction::ChannelFiles {
                channel_id: channel(2),
            },
            json!({"kind": "channel_files", "channel_id": 2}),
        ),
        (
            CleanupAction::FilesOlderThan {
                days: Days::new(30).unwrap(),
            },
            json!({"kind": "files_older_than", "days": 30}),
        ),
        (
            CleanupAction::File {
                file_id: file_id(5),
            },
            json!({"kind": "file", "file_id": 5}),
        ),
    ]
}

#[test]
fn cleanup_target_shapes() {
    for (action, target) in actions() {
        let apply = files(FileRequest::ApplyCleanup(ApplyCleanup {
            target: action,
            deletions: DeletionPolicy::Refuse,
        }));
        assert_frame(
            apply,
            json!({"request_id": 1, "type": "apply_cleanup", "target": target.clone(),
                   "deletions": "refuse"}),
        );
        let plan = files(FileRequest::PlanCleanup {
            target: action.into(),
        });
        assert_frame(
            plan,
            json!({"request_id": 1, "type": "plan_cleanup", "target": target}),
        );
    }
    assert_frame(
        files(FileRequest::FetchStorage),
        json!({"request_id": 1, "type": "fetch_storage"}),
    );
}

#[test]
fn retention_target_is_only_for_plan_cleanup() {
    let target = json!({"kind": "retention", "channel_id": 2, "keep_files": "days_30",
                        "keep_messages": "forever"});
    let plan = files(FileRequest::PlanCleanup {
        target: CleanupTarget::Retention {
            channel_id: channel(2),
            keep_files: Retention::Days30,
            keep_messages: Retention::Forever,
        },
    });
    assert_frame(
        plan,
        json!({"request_id": 1, "type": "plan_cleanup", "target": target.clone()}),
    );
    assert!(serde_json::from_value::<CleanupAction>(target.clone()).is_err());
    let apply =
        json!({"request_id": 1, "type": "apply_cleanup", "target": target, "deletions": "allow"});
    assert!(read(apply).is_err());
}

#[test]
fn gif_settings_read_shapes() {
    let rename = files(FileRequest::RenameGif(RenameGif {
        gif_id: gif_id("g1"),
        name: GifName::new("chien").unwrap(),
    }));
    assert_frame(
        rename,
        json!({"request_id": 1, "type": "rename_gif", "gif_id": "g1", "name": "chien"}),
    );
    let disable = files(FileRequest::SetGifLibrary {
        state: GifLibraryState::Disabled,
    });
    assert_frame(
        disable,
        json!({"request_id": 1, "type": "set_gif_library", "state": "disabled"}),
    );
    let changed = json!({"type": "gif_library_changed", "state": "disabled"});
    assert_eq!(
        serde_json::from_value::<ServerMessage>(changed).unwrap(),
        ServerMessage::GifLibraryChanged {
            state: GifLibraryState::Disabled
        }
    );
}

#[test]
fn file_policy_and_quota_scope_read_shapes() {
    let nobody = files(FileRequest::SetChannelFiles {
        channel_id: channel(2),
        files: FilePolicy::Nobody,
    });
    assert_frame(
        nobody,
        json!({"request_id": 1, "type": "set_channel_files", "channel_id": 2, "files": "nobody"}),
    );
    let member = json!({"code": "storage_quota_reached", "scope": "member"});
    let error = ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Member,
    };
    assert_eq!(serde_json::to_value(&error).unwrap(), member);
    assert_eq!(serde_json::from_value::<ErrorCode>(member).unwrap(), error);
}

/// `body` may be `null`, but not omitted.
#[test]
fn edit_message_needs_its_body_field() {
    let edit = |body: Option<Value>| {
        let mut value = json!({"request_id": 1, "type": "edit_message", "message_id": 9});
        if let Some(body) = body {
            value["body"] = body;
        }
        read(value).map(|frame| frame.message)
    };
    assert!(edit(None).is_err());
    assert!(matches!(
        edit(Some(Value::Null)),
        Ok(ClientMessage::EditMessage { body: None, .. })
    ));
    assert!(matches!(
        edit(Some(json!("x"))),
        Ok(ClientMessage::EditMessage { body: Some(body), .. }) if body.as_str() == "x"
    ));
}

fn file_entries(ids: &[u64]) -> Value {
    ids.iter()
        .map(|id| json!({"id": id, "name": format!("f{id}.bin"), "size": 10, "kind": {"type": "file"}}))
        .collect()
}

/// At most 5 files, without duplicate, on a received frame (F234).
#[test]
fn attachment_limits_hold_on_a_frame() {
    let created = |ids: &[u64]| {
        let value = json!({"type": "message_created", "message": {
            "id": 9, "channel_id": 2, "author_id": 1, "author_nickname": "alice",
            "author_avatar": null, "author_role": 4, "body": null, "attachments": file_entries(ids),
            "mention_spans": [], "kind": "text", "created_at": 0, "edited_at": null,
            "mentions": {"kind": "users", "users": []}, "reply": null,
            "pin": "unpinned", "link_preview": null}});
        serde_json::from_value::<ServerMessage>(value)
    };
    assert!(created(&[1, 2, 3, 4, 5]).is_ok());
    assert!(created(&[1, 2, 3, 4, 5, 6]).is_err());
    assert!(created(&[1, 1]).is_err());
    let edit = |ids: &[u64]| {
        read(
            json!({"request_id": 1, "type": "edit_message", "message_id": 9, "body": null,
                    "remove_attachments": ids}),
        )
    };
    assert!(edit(&[1, 2, 3, 4, 5]).is_ok());
    assert!(edit(&[1, 2, 3, 4, 5, 6]).is_err());
    assert!(edit(&[1, 1]).is_err());
    let send = |ids: &[u64]| {
        read(
            json!({"request_id": 1, "type": "send_message", "channel_id": 2, "body": null,
                    "attachments": ids}),
        )
    };
    assert!(send(&[1, 2, 3, 4, 5]).is_ok());
    assert!(send(&[1, 2, 3, 4, 5, 6]).is_err());
}

/// F30: a frame carrying a message without text nor file is invalid, in
/// both directions.
#[test]
fn message_without_text_nor_file_is_refused() {
    let send = |extra: Value| {
        let mut value = json!({"request_id": 1, "type": "send_message", "channel_id": 2});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value::<ClientFrame>(value)
    };
    assert!(send(json!({"body": null})).is_err());
    assert!(send(json!({"body": null, "attachments": []})).is_err());
    assert!(send(json!({})).is_err());
    assert!(send(json!({"body": null, "attachments": [1]})).is_ok());
    assert!(send(json!({"body": "a"})).is_ok());
    assert!(send(json!({"body": "a", "attachments": [1, 2, 3, 4, 5, 6]})).is_err());
    assert!(send(json!({"body": "a", "attachments": [1, 1]})).is_err());
    let created = json!({"type": "message_created", "message": {
        "id": 9, "channel_id": 2, "author_id": 1, "author_nickname": "alice",
        "author_avatar": null, "author_role": 4, "body": null, "attachments": [], "mention_spans": [], "kind": "text",
        "created_at": 0, "edited_at": null,
        "mentions": {"kind": "users", "users": []}, "reply": null,
        "pin": "unpinned", "link_preview": null}});
    assert!(serde_json::from_value::<ServerMessage>(created).is_err());
    let quote = json!({"state": "available", "message_id": 4, "author_id": 3,
                       "author_nickname": "bob", "body": null, "attachment": null,
                       "mention_spans": [], "kind": "text"});
    assert!(serde_json::from_value::<Reply>(quote).is_err());
}
