//! Protocol 15 (T237), against a real server: a version 14 client is
//! refused; music or videos are always said, the volume of everyone is no
//! more, and nothing is moved in a queue yet.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, PROTOCOL_VERSION, PlaybackEntryId, PlaybackRequest, RequestId,
    ServerMessage,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"salon\"\ntype = \"voice\"";

/// A client speaking version 14 (0.14.0-beta.1) receives
/// `unsupported_version` with version 15, then the connection closes.
#[tokio::test]
async fn version_fourteen_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 15);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 14).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 15 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// F519, F526: what version 15 no longer has, or always asks for, is
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn the_requests_of_version_fourteen_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    for body in [
        r#""type":"set_playback_volume","channel_id":2,"volume":40"#,
        r#""type":"clear_playback_queue","channel_id":2"#,
        r#""type":"stop_playback","channel_id":2"#,
        r#""type":"stop_playback","channel_id":2,"media":"both""#,
        // `before` is required, even for the last place.
        r#""type":"move_playback_entry","entry_id":1"#,
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body}");
    }
    server.shutdown().await;
}

/// F562: until T245, nothing is moved, even by an admin.
#[tokio::test]
async fn nothing_is_moved_yet() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let entry_id = PlaybackEntryId::new(1).unwrap();
    for before in [None, Some(PlaybackEntryId::new(2).unwrap())] {
        let request = PlaybackRequest::MovePlaybackEntry { entry_id, before };
        let (answer, _) = root.ask(ClientMessage::Playback(request)).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState));
    }
    server.shutdown().await;
}
