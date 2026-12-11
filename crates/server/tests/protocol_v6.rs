//! Protocol 6 before its server tasks (T77), against a real server: a
//! version 5 client is refused, `welcome` carries a file token and the
//! default values of the new fields, and every new request answers
//! `invalid_state` until T78, T80 and T82 serve it.

mod common;
mod config_common;
mod policy_common;
mod raw_common;
mod support;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ApplyCleanup, BeginUpload, ChannelId, CleanupAction, CleanupTarget, ClientMessage, Days,
    DeletionPolicy, ErrorCode, FetchGifs, FileId, FileIds, FileLimits, FileName, FilePolicy,
    FileRequest, FileSize, FileToken, GifId, GifLibraryState, GifName, ImportGif, MessageBody,
    MessageId, OutgoingContent, PROTOCOL_VERSION, RenameGif, RequestId, Retention, SendGif,
    ServerMessage, StorageAlert, StorageLimits, UploadContent, UploadId, UploadIds, UploadSpec,
    UploadTarget,
};
use raw_common::{Raw, Received};

fn channel() -> ChannelId {
    ChannelId::new(1).unwrap()
}

fn upload() -> UploadId {
    UploadId::new(1).unwrap()
}

fn gif() -> GifId {
    GifId::new("g1").unwrap()
}

/// Logs in raw and returns the token and the snapshot of `welcome`.
async fn welcome(raw: &mut Raw, client: &Client, nickname: &str) -> (FileToken, ServerMessage) {
    raw.auth(&client.identity, nickname, PROTOCOL_VERSION).await;
    let Received::Message(message) = raw.receive().await else {
        panic!("welcome expected, connection closed");
    };
    match *message {
        ServerMessage::Welcome { file_token, .. } => (file_token, *message),
        other => panic!("welcome expected, got {other:?}"),
    }
}

/// A client speaking version 5 receives `unsupported_version` with version
/// 6, then the connection closes.
#[tokio::test]
async fn a_version_5_client_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 5).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 6 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// `welcome` gives each session its own file token, and the new fields
/// their default values.
#[tokio::test]
async fn welcome_carries_a_token_and_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(
        config("[[channels]]\nname = \"général\"\ntype = \"text\""),
        data.path(),
    )
    .await;
    let (alice, bob) = (Client::new(), Client::new());
    let mut first = Raw::open(server.local_addr()).await;
    let (token_a, message) = welcome(&mut first, &alice, "alice").await;
    let mut second = Raw::open(server.local_addr()).await;
    let (token_b, _) = welcome(&mut second, &bob, "bob").await;
    assert_ne!(token_a, token_b);
    let ServerMessage::Welcome {
        server: snapshot, ..
    } = message
    else {
        unreachable!()
    };
    assert_eq!(snapshot.file_limits, FileLimits::default());
    assert_eq!(snapshot.gif_library, GifLibraryState::Enabled);
    assert_eq!(snapshot.storage_alert, StorageAlert::None);
    assert!(!snapshot.channels.is_empty());
    for channel in &snapshot.channels {
        assert_eq!(channel.files, FilePolicy::Everyone);
        assert_eq!(channel.keep_files, Retention::Forever);
        assert_eq!(channel.keep_messages, Retention::Forever);
    }
    server.shutdown().await;
}

/// `send_message` and `edit_message` in their protocol 6 forms.
fn chat_requests() -> Vec<ClientMessage> {
    let uploads = UploadIds::new(vec![upload()]).unwrap();
    let text = || MessageBody::new("texte").unwrap();
    let removed = FileIds::new(vec![FileId::new(1).unwrap()]).unwrap();
    vec![
        ClientMessage::SendMessage {
            channel_id: channel(),
            content: OutgoingContent::new(None, uploads.clone()).unwrap(),
            reply_to: None,
        },
        ClientMessage::SendMessage {
            channel_id: channel(),
            content: OutgoingContent::new(Some(text()), uploads).unwrap(),
            reply_to: None,
        },
        ClientMessage::EditMessage {
            message_id: MessageId::new(1).unwrap(),
            body: None,
            remove_attachments: FileIds::default(),
        },
        ClientMessage::EditMessage {
            message_id: MessageId::new(1).unwrap(),
            body: Some(text()),
            remove_attachments: removed,
        },
    ]
}

fn upload_and_gif_requests() -> Vec<FileRequest> {
    let spec = UploadSpec {
        name: FileName::new("notes.pdf").unwrap(),
        size: FileSize::new(10).unwrap(),
        content: UploadContent::File,
    };
    let target = UploadTarget::Channel {
        channel_id: channel(),
    };
    vec![
        FileRequest::BeginUpload(BeginUpload { target, file: spec }),
        FileRequest::CancelUpload {
            upload_id: upload(),
        },
        FileRequest::FetchGifs(FetchGifs {
            query: None,
            cursor: None,
        }),
        FileRequest::SendGif(SendGif {
            channel_id: channel(),
            gif_id: gif(),
            reply_to: None,
        }),
        FileRequest::ImportGif(ImportGif {
            upload_id: upload(),
            name: GifName::new("chat").unwrap(),
        }),
        FileRequest::RenameGif(RenameGif {
            gif_id: gif(),
            name: GifName::new("chien").unwrap(),
        }),
        FileRequest::RemoveGif { gif_id: gif() },
    ]
}

fn storage_requests() -> Vec<FileRequest> {
    vec![
        FileRequest::SetChannelFiles {
            channel_id: channel(),
            files: FilePolicy::Admins,
        },
        FileRequest::SetChannelRetention {
            channel_id: channel(),
            keep_files: Retention::Days7,
            keep_messages: Retention::Forever,
        },
        FileRequest::SetStorageLimits(StorageLimits {
            max_file_bytes: FileLimits::default().max_file_bytes,
            total_quota_bytes: None,
            member_quota_bytes: None,
        }),
        FileRequest::SetGifLibrary {
            state: GifLibraryState::Disabled,
        },
        FileRequest::FetchStorage,
        FileRequest::PlanCleanup {
            target: CleanupTarget::ChannelFiles {
                channel_id: channel(),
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

fn new_requests() -> Vec<ClientMessage> {
    let files = [upload_and_gif_requests(), storage_requests()];
    let files = files.into_iter().flatten().map(ClientMessage::Files);
    chat_requests().into_iter().chain(files).collect()
}

/// Until their server task, the new requests and the new forms of
/// `send_message` and `edit_message` answer `invalid_state`, even to an
/// admin; the session stays usable.
#[tokio::test]
async fn new_requests_answer_invalid_state() {
    let mut setup = config_common::setup().await;
    for request in new_requests() {
        let shown = format!("{request:?}");
        let (result, _) = policy_common::ask(&mut setup.chief, request).await;
        assert_eq!(result, Err(ErrorCode::InvalidState), "{shown}");
    }
    let (result, _) = policy_common::ask(&mut setup.chief, ClientMessage::GetConfig).await;
    assert_eq!(result, Ok(()));
    setup.server.shutdown().await;
}
