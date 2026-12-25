//! Protocol 13 (T197), against a real server: a version 12 client is
//! refused, and so are frames out of bounds; a member who asks to change the
//! theme of the server is refused before anything is written (T198).

mod common;
mod files_common;
mod raw_common;
mod storage_common;
mod support;

use std::path::Path;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, BeginUpload, ClientMessage, ErrorCode, FileName,
    FileRequest, FileSize, MAX_THEME_BACKGROUND_BYTES, MAX_THEME_BYTES, PROTOCOL_VERSION,
    RequestId, ServerMessage, ThemeEvent, ThemeRequest, ThemeValues, UploadContent, UploadId,
    UploadSpec, UploadTarget,
};
use files_common::{Session, file, stored_files};
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// A client speaking version 12 (0.12.0) receives `unsupported_version` with
/// version 13, then the connection closes.
#[tokio::test]
async fn version_twelve_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 13);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 12).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 13 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// Out of the bounds of their types, the requests of version 13 are
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn frames_out_of_bounds_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let set = |values: &str, background: &str| {
        format!(r#""type":"set_server_theme","values":"{values}","background":{background}"#)
    };
    let begin = |format: &str, width: u64, height: u64| {
        format!(
            r#""type":"begin_upload","target":{{"kind":"theme_background"}},"file":{{"name":"a","size":9,"kind":{{"type":"image","format":"{format}","width":{width},"height":{height}}},"thumbnail_size":null}}"#
        )
    };
    for body in [
        set("", "null"),
        set(&"a".repeat(MAX_THEME_BYTES + 1), "null"),
        // Few enough characters, too many bytes.
        set(&"é".repeat(MAX_THEME_BYTES / 2 + 1), "null"),
        set(r"a\u0000", "null"),
        set("a", "0"),
        r#""type":"set_server_theme","values":"a""#.to_owned(),
        begin("webp", 10, 10),
        begin("png", 0, 10),
        begin("png", 10, 2_561),
        // Each side fits, the surface does not.
        begin("png", 1_921, 1_920),
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body:.90}");
    }
    server.shutdown().await;
}

/// `begin_upload` of a background image of `size` bytes.
fn background(size: u64) -> ClientMessage {
    let content = UploadContent::Background {
        format: BackgroundFormat::Jpeg,
        dimensions: BackgroundDimensions::new(2_560, 1_440).unwrap(),
    };
    let spec = UploadSpec {
        name: FileName::new("fond.jpg").unwrap(),
        size: FileSize::new(size).unwrap(),
        content,
    };
    let begin = BeginUpload::new(UploadTarget::ThemeBackground, spec).unwrap();
    ClientMessage::Files(FileRequest::BeginUpload(begin))
}

/// Every request that changes the theme of the server, wrong values and
/// images included.
fn theme_changes() -> Vec<ClientMessage> {
    let set = |background| {
        ClientMessage::Theme(ThemeRequest::SetServerTheme {
            values: ThemeValues::new("a".repeat(MAX_THEME_BYTES)).unwrap(),
            background,
        })
    };
    vec![
        set(None),
        set(UploadId::new(1).ok()),
        ClientMessage::Theme(ThemeRequest::RemoveServerTheme),
        background(900),
        background(MAX_THEME_BACKGROUND_BYTES + 1),
    ]
}

/// Uploads the database of a stopped server holds, ever reserved included:
/// the last identifier given.
fn uploads_ever(data: &Path) -> i64 {
    let database = rusqlite::Connection::open(data.join("disvoice.sqlite")).unwrap();
    let last = "SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence WHERE name = 'uploads'";
    database.query_row(last, [], |row| row.get(0)).unwrap()
}

/// F507: the role is told before anything else: a member learns nothing of
/// what is wrong in the request, nothing is written, nothing is announced.
/// Reading the theme is open to them.
#[tokio::test]
async fn a_member_changes_no_theme_and_writes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(root.server.theme, None);
    assert_eq!(alice.server.theme, None);
    let told = |message: &ServerMessage| matches!(message, ServerMessage::Theme(_));
    for request in theme_changes() {
        let (answer, before) = alice.ask(request.clone()).await;
        assert_eq!(answer, Err(ErrorCode::Forbidden), "{request:?}");
        assert!(!before.iter().any(told), "{before:?}");
    }
    let read = ClientMessage::Theme(ThemeRequest::FetchServerTheme);
    let (answer, before) = alice.ask(read).await;
    assert_eq!(answer, Ok(()));
    assert!(!before.iter().any(told), "{before:?}");
    let answer = alice.wait_for(told).await;
    let ServerMessage::Theme(ThemeEvent::ServerTheme { theme, .. }) = answer else {
        panic!("server_theme expected, got {answer:?}")
    };
    assert_eq!(theme, None);
    let report = storage_common::fetch(&mut root).await.unwrap();
    assert_eq!(report.server_theme_bytes, 0);
    assert_eq!(stored_files(data.path()), 0);
    server.shutdown().await;
    assert_eq!(uploads_ever(data.path()), 0);
}

/// The check of `uploads_ever`: an ordinary upload does leave its trace.
#[tokio::test]
async fn an_ordinary_upload_leaves_a_trace() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let channel = alice.channel("général");
    alice.begin(channel, file("a.bin", 9)).await.unwrap();
    server.shutdown().await;
    assert_eq!(uploads_ever(data.path()), 1);
}
