//! Protocol 17 (T267), against a real server: a version 16 client is refused;
//! the role of protocol 16 is no more, and a request about the roles is asked
//! with all its fields, bounded.

mod common;
mod files_common;
mod raw_common;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ErrorCode, PROTOCOL_VERSION, RequestId, ServerMessage};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// A client speaking version 16 (0.15) receives `unsupported_version` with
/// the version of the server, then the connection closes.
#[tokio::test]
async fn version_sixteen_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 16).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    let server_version = PROTOCOL_VERSION;
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// F592, F594: what version 17 no longer has, a value out of bounds or a
/// missing field is `malformed_message`, even for an admin.
#[tokio::test]
async fn wrong_requests_about_the_roles_are_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let long = "x".repeat(33);
    for body in [
        r#""type":"set_role","user_id":1,"role":"admin""#.to_owned(),
        r#""type":"grant_role","user_id":1"#.to_owned(),
        r#""type":"create_role","name":"","color":"pink","parent_id":3"#.to_owned(),
        format!(r#""type":"create_role","name":"{long}","color":"pink","parent_id":3"#),
        r#""type":"create_role","name":"a","color":"mauve","parent_id":3"#.to_owned(),
        r#""type":"create_role","name":"a","color":"pink","parent_id":null"#.to_owned(),
        r#""type":"set_role_right","role_id":4,"right":"all","state":"given""#.to_owned(),
        r#""type":"fetch_offline_members","query":null,"after":null"#.to_owned(),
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
