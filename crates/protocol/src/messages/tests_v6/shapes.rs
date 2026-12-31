//! JSON shape of the version 6 frames: each one is compared to a
//! hand-written JSON based on `docs/PROTOCOL.md` (field names, variants).

use serde_json::{Value, json};

use super::{
    assert_frame, attachment, channel, file_id, gif_id, image, limits, message_id,
    new_server_messages, upload_id,
};
use crate::*;

fn server(message: &ServerMessage) -> Value {
    serde_json::to_value(message).unwrap()
}

fn chat_message(content: MessageContent, reply: Option<Reply>) -> ChatMessage {
    ChatMessage {
        id: message_id(9),
        channel_id: channel(2),
        author_id: UserId::new(1).unwrap(),
        author_nickname: Nickname::new("alice").unwrap(),
        author_avatar: None,
        author_role: RoleId::new(4).unwrap(),
        content,
        created_at: Timestamp(0),
        edited_at: None,
        mentions: MentionSet::none(),
        reply,
        pin: PinState::Unpinned,
        link_preview: None,
    }
}

/// `message_created` with 5 files of this name, quoting a message of 2,000
/// four-byte characters.
pub(super) fn largest_message_created(name: &str) -> ServerMessage {
    let longest = MessageBody::new("😀".repeat(MAX_MESSAGE_CHARS)).unwrap();
    let files = (1..=MAX_ATTACHMENTS as u64)
        .map(|id| attachment(id, name, image(MAX_PIXEL_SIZE, MAX_PIXEL_SIZE)))
        .collect();
    let content = TextContent::new(Some(longest.clone()), files).unwrap();
    let quote = QuotedText::new(Some(longest), Some(FileName::new(name).unwrap())).unwrap();
    let reply = Reply::Available {
        message_id: message_id(4),
        author_id: UserId::new(3).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        content: quote.into(),
    };
    ServerMessage::MessageCreated {
        message: chat_message(content.into(), Some(reply)),
    }
}

#[test]
fn begin_upload_shapes() {
    let image_spec = UploadSpec {
        name: FileName::new("photo.png").unwrap(),
        size: FileSize::new(5000).unwrap(),
        content: UploadContent::Image {
            format: ImageFormat::Jpeg,
            width: PixelSize::new(800).unwrap(),
            height: PixelSize::new(600).unwrap(),
            thumbnail_size: ThumbnailSize::new(900).unwrap(),
        },
    };
    let begin = ClientMessage::Files(FileRequest::BeginUpload(
        BeginUpload::new(
            UploadTarget::Channel {
                channel_id: channel(2),
            },
            image_spec,
        )
        .unwrap(),
    ));
    assert_frame(
        begin,
        json!({"request_id": 1, "type": "begin_upload",
               "target": {"kind": "channel", "channel_id": 2},
               "file": {"name": "photo.png", "size": 5000,
                        "kind": {"type": "image", "format": "jpeg", "width": 800, "height": 600},
                        "thumbnail_size": 900}}),
    );
    let file_spec = UploadSpec {
        name: FileName::new("notes.pdf").unwrap(),
        size: FileSize::new(10).unwrap(),
        content: UploadContent::File,
    };
    let begin = ClientMessage::Files(FileRequest::BeginUpload(
        BeginUpload::new(UploadTarget::GifLibrary, file_spec).unwrap(),
    ));
    assert_frame(
        begin,
        json!({"request_id": 1, "type": "begin_upload", "target": {"kind": "gif_library"},
               "file": {"name": "notes.pdf", "size": 10, "kind": {"type": "file"},
                        "thumbnail_size": null}}),
    );
    let cancel = ClientMessage::Files(FileRequest::CancelUpload {
        upload_id: upload_id(4),
    });
    assert_frame(
        cancel,
        json!({"request_id": 1, "type": "cancel_upload", "upload_id": 4}),
    );
}

#[test]
fn message_requests_shapes() {
    let uploads = UploadIds::new(vec![upload_id(3), upload_id(1)]).unwrap();
    let send = ClientMessage::SendMessage {
        channel_id: channel(2),
        content: OutgoingContent::new(None, uploads).unwrap(),
        reply_to: None,
    };
    assert_frame(
        send,
        json!({"request_id": 1, "type": "send_message", "channel_id": 2, "body": null,
               "attachments": [3, 1], "reply_to": null}),
    );
    let edit = ClientMessage::EditMessage {
        message_id: message_id(9),
        body: Some(MessageBody::new("corrigé").unwrap()),
        remove_attachments: FileIds::new(vec![file_id(7)]).unwrap(),
    };
    assert_frame(
        edit,
        json!({"request_id": 1, "type": "edit_message", "message_id": 9, "body": "corrigé",
               "remove_attachments": [7]}),
    );
    // Version 5 form: `attachments` and `remove_attachments` omitted.
    let omitted = json!({"request_id": 1, "type": "edit_message", "message_id": 9, "body": "a"});
    let parsed: ClientFrame = serde_json::from_value(omitted).unwrap();
    assert!(matches!(
        parsed.message,
        ClientMessage::EditMessage { remove_attachments, .. } if remove_attachments.is_empty()
    ));
}

#[test]
fn chat_message_and_reply_shapes() {
    let content = TextContent::new(
        None,
        vec![
            attachment(5, "a.png", image(800, 600)),
            attachment(6, "notes.pdf", FileKind::File),
        ],
    )
    .unwrap();
    let quote = QuotedText::new(None, Some(FileName::new("b.gif").unwrap())).unwrap();
    let reply = Reply::Available {
        message_id: message_id(4),
        author_id: UserId::new(3).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        content: quote.into(),
    };
    let value = serde_json::to_value(chat_message(content.into(), Some(reply))).unwrap();
    assert_eq!(value["body"], Value::Null);
    assert_eq!(
        value["attachments"],
        json!([{"id": 5, "name": "a.png", "size": 2048,
                "kind": {"type": "image", "format": "png", "width": 800, "height": 600}},
               {"id": 6, "name": "notes.pdf", "size": 2048, "kind": {"type": "file"}}])
    );
    assert_eq!(
        value["reply"],
        json!({"state": "available", "message_id": 4, "author_id": 3,
               "author_nickname": "bob", "body": null, "attachment": "b.gif",
               "mention_spans": [], "kind": "text"})
    );
}

#[test]
fn gif_requests_shapes() {
    let fetch = ClientMessage::Files(FileRequest::FetchGifs(FetchGifs {
        query: None,
        cursor: None,
    }));
    assert_frame(
        fetch,
        json!({"request_id": 1, "type": "fetch_gifs", "query": null, "cursor": null}),
    );
    let send = ClientMessage::Files(FileRequest::SendGif(SendGif {
        channel_id: channel(2),
        gif_id: gif_id("a_B-9"),
        reply_to: Some(message_id(4)),
    }));
    assert_frame(
        send,
        json!({"request_id": 1, "type": "send_gif", "channel_id": 2, "gif_id": "a_B-9",
               "reply_to": 4}),
    );
    let import = ClientMessage::Files(FileRequest::ImportGif(ImportGif {
        upload_id: upload_id(3),
        name: GifName::new("chat").unwrap(),
    }));
    assert_frame(
        import,
        json!({"request_id": 1, "type": "import_gif", "upload_id": 3, "name": "chat"}),
    );
    let remove = ClientMessage::Files(FileRequest::RemoveGif {
        gif_id: gif_id("g"),
    });
    assert_frame(
        remove,
        json!({"request_id": 1, "type": "remove_gif", "gif_id": "g"}),
    );
}

#[test]
fn settings_shapes() {
    let retention = ClientMessage::Files(FileRequest::SetChannelRetention {
        channel_id: channel(2),
        keep_files: Retention::Days7,
        keep_messages: Retention::Forever,
    });
    assert_frame(
        retention,
        json!({"request_id": 1, "type": "set_channel_retention", "channel_id": 2,
               "keep_files": "days_7", "keep_messages": "forever"}),
    );
    let limits = ClientMessage::Files(FileRequest::SetStorageLimits(limits()));
    assert_frame(
        limits,
        json!({"request_id": 1, "type": "set_storage_limits", "max_file_bytes": 20_971_520,
               "total_quota_bytes": 1_073_741_824_u64, "member_quota_bytes": null,
               "alert_percent": 90}),
    );
    let zero = json!({"request_id": 1, "type": "set_storage_limits", "max_file_bytes": 20_971_520,
                      "total_quota_bytes": 0, "member_quota_bytes": null,
                      "alert_percent": 80});
    assert!(serde_json::from_value::<ClientFrame>(zero).is_err());
    // F267: the threshold goes from 1 to 100 %, and is required.
    let threshold = |percent: Value| {
        json!({"request_id": 1, "type": "set_storage_limits", "max_file_bytes": 20_971_520,
               "total_quota_bytes": null, "member_quota_bytes": null, "alert_percent": percent})
    };
    for (percent, accepted) in [(0, false), (1, true), (100, true), (101, false)] {
        let parsed = serde_json::from_value::<ClientFrame>(threshold(json!(percent)));
        assert_eq!(parsed.is_ok(), accepted, "{percent}");
    }
    assert!(serde_json::from_value::<ClientFrame>(threshold(Value::Null)).is_err());
    let files = ClientMessage::Files(FileRequest::SetChannelFiles {
        channel_id: channel(2),
        files: FilePolicy::Admins,
    });
    assert_frame(
        files,
        json!({"request_id": 1, "type": "set_channel_files", "channel_id": 2, "files": "admins"}),
    );
    for (retention, text) in [
        (Retention::Days30, "days_30"),
        (Retention::Days90, "days_90"),
        (Retention::Days365, "days_365"),
    ] {
        assert_eq!(serde_json::to_value(retention).unwrap(), json!(text));
    }
    assert_eq!(FilePolicy::default(), FilePolicy::Everyone);
    assert_eq!(Retention::default(), Retention::Forever);
    assert_eq!(GifLibraryState::default(), GifLibraryState::Enabled);
    assert_eq!(QuotaSource::default(), QuotaSource::Settings);
    assert_eq!(
        serde_json::to_value(QuotaSource::Settings).unwrap(),
        json!("settings")
    );
}

#[test]
fn server_messages_shapes() {
    let shapes = [
        json!({"type": "upload_ready", "request_id": 1, "upload_id": 1}),
        json!({"type": "gifs", "request_id": 2, "items": [{"id": "g1", "name": "chat",
               "size": 100, "width": 400, "height": 300}], "next": null}),
        json!({"type": "file_limits_changed", "limits": {"max_file_bytes": 10_485_760}}),
        json!({"type": "gif_library_changed", "state": "enabled"}),
        json!({"type": "storage", "request_id": 3, "database_bytes": 1, "files_bytes": 2,
               "gif_library_bytes": 3, "avatars_bytes": 4, "server_photo_bytes": u64::MAX,
               "server_theme_bytes": u64::MAX,
               "link_previews_bytes": u64::MAX,
               "direct_messages": {"conversations": u64::MAX, "messages": u64::MAX,
                                   "files": u64::MAX, "bytes": u64::MAX},
               "disk_free_bytes": u64::MAX,
               "disk_total_bytes": u64::MAX, "max_file_bytes": 20_971_520,
               "total_quota_bytes": 1_073_741_824_u64, "member_quota_bytes": null,
               "alert_percent": 90, "total_quota_source": "environment",
               "channels": [
                   {"channel_id": 1, "messages": u64::MAX, "files": u64::MAX, "bytes": u64::MAX},
                   {"channel_id": 2, "messages": u64::MAX, "files": u64::MAX, "bytes": u64::MAX}],
               "largest": [{"file_id": 5, "channel_id": 2, "message_id": 9, "name": "gros.iso",
                            "size": 4096, "author_nickname": "alice", "created_at": 1000}]}),
        json!({"type": "cleanup_plan", "request_id": 4,
               "target": {"kind": "channel_files", "channel_id": 2},
               "count": {"messages": 1, "files": 2, "bytes": 3}}),
        json!({"type": "cleanup_applied", "request_id": 5,
               "target": {"kind": "file", "file_id": 5},
               "count": {"messages": 1, "files": 2, "bytes": 3}}),
        json!({"type": "history_reset", "channel_id": 2}),
        json!({"type": "storage_alert",
               "alert": {"kind": "near_limit", "quota": 85, "disk": null, "threshold": 80}}),
    ];
    for (message, expected) in new_server_messages().iter().zip(shapes) {
        assert_eq!(server(message), expected);
    }
    assert_eq!(
        serde_json::to_value(StorageAlert::None).unwrap(),
        json!({"kind": "none"})
    );
}

#[test]
fn error_codes_shapes() {
    let errors = [
        (
            ErrorCode::FilesNotAllowed,
            json!({"code": "files_not_allowed"}),
        ),
        (
            ErrorCode::FileTooLarge {
                max_bytes: FileLimits::default().max_file_bytes,
            },
            json!({"code": "file_too_large", "max_bytes": 10_485_760}),
        ),
        (
            ErrorCode::StorageQuotaReached {
                scope: QuotaScope::Server,
            },
            json!({"code": "storage_quota_reached", "scope": "server"}),
        ),
        (
            ErrorCode::TooManyUploads,
            json!({"code": "too_many_uploads"}),
        ),
        (ErrorCode::UnknownUpload, json!({"code": "unknown_upload"})),
        (
            ErrorCode::UploadIncomplete,
            json!({"code": "upload_incomplete"}),
        ),
        (
            ErrorCode::GifLibraryDisabled,
            json!({"code": "gif_library_disabled"}),
        ),
        (ErrorCode::NotAGif, json!({"code": "not_a_gif"})),
        (
            ErrorCode::TotalQuotaLocked,
            json!({"code": "total_quota_locked"}),
        ),
    ];
    for (error, expected) in errors {
        assert_eq!(serde_json::to_value(error).unwrap(), expected);
    }
}
