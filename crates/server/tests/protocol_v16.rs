//! Protocol 16 (T257), against a real server: a version 15 client is
//! refused, and a page of members is asked with all its fields, bounded.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ErrorCode, PROTOCOL_VERSION, RequestId, ServerMessage};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// A client speaking version 15 (0.14) receives `unsupported_version` with
/// version 16, then the connection closes.
#[tokio::test]
async fn version_fifteen_clients_are_refused() {
    assert_eq!(PROTOCOL_VERSION, 16);
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 15).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 16 });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// F584: a page without all its fields, or with one out of bounds, is
/// `malformed_message`, even for an admin.
#[tokio::test]
async fn incomplete_pages_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let long = "x".repeat(33);
    for body in [
        r#""type":"fetch_offline_members""#.to_owned(),
        r#""type":"fetch_offline_members","query":null"#.to_owned(),
        r#""type":"fetch_bans","after":null"#.to_owned(),
        r#""type":"fetch_bans","query":"","after":null"#.to_owned(),
        format!(r#""type":"fetch_offline_members","query":"{long}","after":null"#),
        // The date of a cursor is always said, even without one.
        r#""type":"fetch_offline_members","query":null,"after":{"user_id":2}"#.to_owned(),
        r#""type":"fetch_bans","query":null,"after":{"banned_at":1,"public_key":"00"}"#.to_owned(),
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
