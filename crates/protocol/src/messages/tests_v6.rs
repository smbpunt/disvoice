//! Frames added or modified by version 6 (V1.6): round trip of each new
//! message, and frames that must be refused.

use serde_json::{Value, json};

use crate::*;

mod reads;
mod shapes;

fn channel(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

fn message_id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

fn upload_id(id: u64) -> UploadId {
    UploadId::new(id).unwrap()
}

fn file_id(id: u64) -> FileId {
    FileId::new(id).unwrap()
}

fn gif_id(text: &str) -> GifId {
    GifId::new(text).unwrap()
}

fn frame(message: ClientMessage) -> Value {
    serde_json::to_value(ClientFrame {
        request_id: RequestId(1),
        message,
    })
    .unwrap()
}

/// The message gives this hand-written frame, and the frame reads back as
/// the message.
fn assert_frame(message: ClientMessage, expected: Value) {
    assert_eq!(frame(message.clone()), expected);
    let read: ClientFrame = serde_json::from_value(expected).unwrap();
    assert_eq!(read.message, message);
}

fn image(width: u64, height: u64) -> FileKind {
    FileKind::Image {
        format: ImageFormat::Png,
        width: PixelSize::new(width).unwrap(),
        height: PixelSize::new(height).unwrap(),
    }
}

fn attachment(id: u64, name: &str, kind: FileKind) -> Attachment {
    Attachment {
        id: file_id(id),
        name: FileName::new(name).unwrap(),
        size: FileSize::new(2048).unwrap(),
        kind,
    }
}

fn limits() -> StorageLimits {
    StorageLimits {
        max_file_bytes: MaxFileSize::new(20 * 1024 * 1024).unwrap(),
        total_quota_bytes: Some(QuotaBytes::new(1 << 30).unwrap()),
        member_quota_bytes: None,
        alert_percent: AlertPercent::new(90).unwrap(),
    }
}

fn stored_file(name: &str) -> StoredFile {
    StoredFile {
        file_id: file_id(5),
        channel_id: channel(2),
        message_id: message_id(9),
        name: FileName::new(name).unwrap(),
        size: FileSize::new(4096).unwrap(),
        author_nickname: Nickname::new("alice").unwrap(),
        created_at: Timestamp(1_000),
    }
}

fn storage_report(channels: usize, largest: Vec<StoredFile>) -> StorageReport {
    StorageReport {
        request_id: RequestId(3),
        database_bytes: 1,
        files_bytes: 2,
        gif_library_bytes: 3,
        avatars_bytes: 4,
        server_photo_bytes: u64::MAX,
        link_previews_bytes: u64::MAX,
        direct_messages: DirectStorage {
            conversations: u64::MAX,
            messages: u64::MAX,
            files: u64::MAX,
            bytes: u64::MAX,
        },
        disk_free_bytes: u64::MAX,
        disk_total_bytes: u64::MAX,
        limits: limits(),
        total_quota_source: QuotaSource::Environment,
        channels: (1..=channels as u64)
            .map(|id| ChannelStorage {
                channel_id: channel(id),
                messages: u64::MAX,
                files: u64::MAX,
                bytes: u64::MAX,
            })
            .collect(),
        largest,
    }
}

fn upload_requests() -> Vec<FileRequest> {
    let spec = UploadSpec {
        name: FileName::new("photo.png").unwrap(),
        size: FileSize::new(5000).unwrap(),
        content: UploadContent::Image {
            format: ImageFormat::Png,
            width: PixelSize::new(800).unwrap(),
            height: PixelSize::new(600).unwrap(),
            thumbnail_size: ThumbnailSize::new(900).unwrap(),
        },
    };
    vec![
        FileRequest::BeginUpload(
            BeginUpload::new(
                UploadTarget::Channel {
                    channel_id: channel(2),
                },
                spec,
            )
            .unwrap(),
        ),
        FileRequest::CancelUpload {
            upload_id: upload_id(1),
        },
    ]
}

fn gif_requests() -> Vec<FileRequest> {
    vec![
        FileRequest::FetchGifs(FetchGifs {
            query: Some(SearchQuery::new("chat").unwrap()),
            cursor: Some(GifCursor::new("p2").unwrap()),
        }),
        FileRequest::SendGif(SendGif {
            channel_id: channel(2),
            gif_id: gif_id("g1"),
            reply_to: None,
        }),
        FileRequest::ImportGif(ImportGif {
            upload_id: upload_id(3),
            name: GifName::new("chat qui danse").unwrap(),
        }),
        FileRequest::RenameGif(RenameGif {
            gif_id: gif_id("g1"),
            name: GifName::new("chien").unwrap(),
        }),
        FileRequest::RemoveGif {
            gif_id: gif_id("g1"),
        },
    ]
}

fn storage_requests() -> Vec<FileRequest> {
    vec![
        FileRequest::SetChannelFiles {
            channel_id: channel(2),
            files: FilePolicy::Nobody,
        },
        FileRequest::SetChannelRetention {
            channel_id: channel(2),
            keep_files: Retention::Days90,
            keep_messages: Retention::Days365,
        },
        FileRequest::SetStorageLimits(limits()),
        FileRequest::SetGifLibrary {
            state: GifLibraryState::Disabled,
        },
        FileRequest::FetchStorage,
        FileRequest::PlanCleanup {
            target: CleanupTarget::Retention {
                channel_id: channel(2),
                keep_files: Retention::Days7,
                keep_messages: Retention::Forever,
            },
        },
        FileRequest::ApplyCleanup(ApplyCleanup {
            target: CleanupAction::FilesOlderThan {
                days: Days::new(30).unwrap(),
            },
            deletions: DeletionPolicy::Allow,
        }),
    ]
}

fn new_client_messages() -> Vec<ClientMessage> {
    let uploads = UploadIds::new(vec![upload_id(2), upload_id(1)]).unwrap();
    let chat = [
        ClientMessage::SendMessage {
            channel_id: channel(2),
            content: OutgoingContent::new(None, uploads).unwrap(),
            reply_to: Some(message_id(4)),
        },
        ClientMessage::EditMessage {
            message_id: message_id(9),
            body: None,
            remove_attachments: FileIds::new(vec![file_id(7)]).unwrap(),
        },
    ];
    let requests = [upload_requests(), gif_requests(), storage_requests()];
    let files = requests.into_iter().flatten().map(ClientMessage::Files);
    chat.into_iter().chain(files).collect()
}

fn gif_page() -> GifPage {
    GifPage {
        request_id: RequestId(2),
        items: vec![GifItem {
            id: gif_id("g1"),
            name: GifName::new("chat").unwrap(),
            size: FileSize::new(100).unwrap(),
            width: PixelSize::new(400).unwrap(),
            height: PixelSize::new(300).unwrap(),
        }],
        next: None,
    }
}

fn new_server_messages() -> Vec<ServerMessage> {
    use ServerMessage::*;
    let count = CleanupCount {
        messages: 1,
        files: 2,
        bytes: 3,
    };
    vec![
        UploadReady {
            request_id: RequestId(1),
            upload_id: upload_id(1),
        },
        Gifs(gif_page()),
        FileLimitsChanged {
            limits: FileLimits::default(),
        },
        GifLibraryChanged {
            state: GifLibraryState::Enabled,
        },
        Storage(storage_report(2, vec![stored_file("gros.iso")])),
        CleanupPlan(CleanupReport {
            request_id: RequestId(4),
            target: CleanupTarget::ChannelFiles {
                channel_id: channel(2),
            },
            count,
        }),
        CleanupApplied(CleanupReport {
            request_id: RequestId(5),
            target: CleanupTarget::File {
                file_id: file_id(5),
            },
            count,
        }),
        HistoryReset {
            channel_id: channel(2),
        },
        StorageAlert {
            alert: crate::StorageAlert::NearLimit(
                NearLimit::new(Some(Percent::new(85).unwrap()), None, AlertPercent::DEFAULT)
                    .unwrap(),
            ),
        },
    ]
}

fn new_error_codes() -> Vec<ErrorCode> {
    vec![
        ErrorCode::FilesNotAllowed,
        ErrorCode::FileTooLarge {
            max_bytes: FileLimits::default().max_file_bytes,
        },
        ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Member,
        },
        ErrorCode::TooManyUploads,
        ErrorCode::UnknownUpload,
        ErrorCode::UploadIncomplete,
        ErrorCode::GifLibraryDisabled,
        ErrorCode::NotAGif,
        ErrorCode::TotalQuotaLocked,
    ]
}

/// Constants of versions 6 and 7 (T89: alert threshold, total quota of
/// the environment).
#[test]
fn v6_constants() {
    assert_eq!((MAX_ATTACHMENTS, MAX_PENDING_UPLOADS), (5, 10));
    assert_eq!(DEFAULT_MAX_FILE_BYTES, 10 * 1024 * 1024);
    assert_eq!(UPLOAD_TTL_SECS, 600);
    assert_eq!(
        (GIF_PAGE_SIZE, LARGEST_FILES, MAX_STORAGE_CHANNELS),
        (24, 20, 200)
    );
    assert_eq!(DEFAULT_STORAGE_ALERT_PERCENT, 80);
    assert_eq!(AlertPercent::default().get(), 80);
}

#[test]
fn new_messages_round_trip() {
    for message in new_client_messages() {
        let json = serde_json::to_string(&ClientFrame {
            request_id: RequestId(1),
            message: message.clone(),
        })
        .unwrap();
        let back: ClientFrame = serde_json::from_str(&json).unwrap();
        assert_eq!(back.message, message, "{json}");
    }
    for message in new_server_messages() {
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&json).unwrap(),
            message,
            "{json}"
        );
    }
    for error in new_error_codes() {
        let message = ServerMessage::Error {
            request_id: Some(RequestId(1)),
            error,
        };
        let json = serde_json::to_string(&message).unwrap();
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&json).unwrap(),
            message
        );
    }
}

/// Version 5 frames that changed shape are refused.
#[test]
fn version_five_shapes_are_refused() {
    let message = json!({"id": 9, "channel_id": 2, "author_id": 1, "author_nickname": "alice",
        "body": "a", "created_at": 0, "edited_at": null,
        "mentions": {"kind": "users", "users": []}, "reply": null,
        "pin": "unpinned", "link_preview": null});
    assert!(serde_json::from_value::<ChatMessage>(message).is_err());
    let welcome = |extra: Option<&str>| {
        let mut snapshot = json!({"name": "s", "access": "public", "default_bitrate": 64,
            "categories": [], "channels": [], "users": [], "voice_states": [], "unread": [], "shares": [],
            "webcams": [], "video_limits": VideoLimits::default(), "priority_attenuation_percent": 70,
            "file_limits": {"max_file_bytes": 10485760}, "gif_library": "enabled",
            "storage_alert": {"kind": "none"}, "member_count": 1, "photo": null, "direct_peers": [],
            "profile_features": {"photos": "enabled", "links": "enabled", "taglines": "enabled"},
            "features": {"direct_messages": "enabled", "groups": "enabled",
                         "server_photo": "enabled", "link_previews": "enabled"}});
        let mut value = json!({"type": "welcome", "user_id": 1, "nickname": "alice", "role": "member",
                   "direct_policy": "everyone", "blocked": []});
        if let Some(token) = extra {
            value["file_token"] = json!(token);
        }
        value["server"] = snapshot.take();
        serde_json::from_value::<ServerMessage>(value)
    };
    assert!(welcome(None).is_err());
    assert!(welcome(Some(&"A".repeat(43))).is_ok());
    assert!(welcome(Some(&"A".repeat(44))).is_err());
}

/// The largest answers fit in a 64 KiB frame: `storage` with its 200
/// channels and its 20 files of 255 four-byte characters, a full page of
/// GIFs, and a message with 5 files quoting another one.
#[test]
fn largest_v6_frames_fit() {
    let name = "😀".repeat(MAX_FILE_NAME_CHARS);
    let largest = (0..LARGEST_FILES).map(|_| stored_file(&name)).collect();
    let storage = ServerMessage::Storage(storage_report(MAX_STORAGE_CHANNELS, largest));
    let gifs = ServerMessage::Gifs(GifPage {
        request_id: RequestId(u32::MAX),
        items: (0..GIF_PAGE_SIZE)
            .map(|_| GifItem {
                id: gif_id(&"g".repeat(MAX_GIF_ID_CHARS)),
                name: GifName::new("😀".repeat(MAX_NAME_CHARS)).unwrap(),
                size: FileSize::new(MAX_FILE_BYTES).unwrap(),
                width: PixelSize::new(MAX_PIXEL_SIZE).unwrap(),
                height: PixelSize::new(MAX_PIXEL_SIZE).unwrap(),
            })
            .collect(),
        next: Some(GifCursor::new("c".repeat(MAX_GIF_CURSOR_CHARS)).unwrap()),
    });
    let created = shapes::largest_message_created(&name);
    for message in [storage, gifs, created] {
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.len() <= MAX_FRAME_BYTES, "{} bytes", json.len());
    }
}
