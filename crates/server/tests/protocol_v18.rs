//! Protocol 18 (T283), against real servers: the versions accepted, a
//! signature that holds for one certificate, and the strict reading of what
//! the clients send.

mod common;
mod files_common;
mod raw_common;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ErrorCode, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, ServerMessage, Status,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// Opens a connection, shows an `auth` of this version, and gives the answer.
async fn answer(server: std::net::SocketAddr, protocol_version: u32) -> ServerMessage {
    let mut raw = Raw::open(server).await;
    let client = Client::new();
    let key = client.identity.public_key().to_string();
    raw.auth(&client.identity, &key[..16], protocol_version)
        .await;
    match raw.receive().await {
        Received::Message(message) => *message,
        Received::Closed => panic!("closed without an answer"),
    }
}

/// F623: only a client under the minimum is refused; a newer one decides by
/// itself whether it takes this server.
#[tokio::test]
async fn only_clients_under_the_minimum_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let refused = answer(server.local_addr(), OLDEST_PROTOCOL_VERSION - 1).await;
    let server_version = PROTOCOL_VERSION;
    assert!(
        matches!(
            refused,
            ServerMessage::Error { error: ErrorCode::UnsupportedVersion { server_version: told }, .. }
                if told == server_version
        ),
        "{refused:?}"
    );
    for version in [
        OLDEST_PROTOCOL_VERSION,
        PROTOCOL_VERSION,
        PROTOCOL_VERSION + 1,
    ] {
        let answer = answer(server.local_addr(), version).await;
        assert!(
            matches!(answer, ServerMessage::Welcome(_)),
            "{version}: {answer:?}"
        );
    }
    server.shutdown().await;
}

/// F625: a hostile server passes on the challenge of another one, and the
/// member signs it for the certificate they see. That answer opens nothing on
/// the other server, where their own one does.
#[tokio::test]
async fn a_challenge_passed_on_by_another_server_is_refused() {
    let (hostile_data, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let hostile = start_server(config(""), hostile_data.path()).await;
    let server = start_server(config(""), data.path()).await;
    let alice = Client::new();

    let seen = Raw::open(hostile.local_addr()).await;
    let mut passed_on = Raw::open(server.local_addr()).await;
    assert_ne!(seen.certificate, passed_on.certificate);
    let signed = alice
        .identity
        .sign_challenge(&passed_on.challenge, &seen.certificate);
    passed_on
        .auth_signed(&alice.identity, "alice", PROTOCOL_VERSION, signed)
        .await;
    let ServerMessage::Error { error, .. } = passed_on.error().await else {
        unreachable!()
    };
    assert_eq!(error, ErrorCode::AuthenticationFailed);
    assert!(matches!(passed_on.receive().await, Received::Closed));

    let mut direct = Raw::open(server.local_addr()).await;
    direct.log_in(&alice.identity, "alice").await;
    hostile.shutdown().await;
    server.shutdown().await;
}

/// F622: a value that this version does not know is refused when a client
/// sends it, in a session or in its `auth`, and nothing changes.
#[tokio::test]
async fn unknown_values_of_a_client_are_refused_and_change_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let before = root.server.clone();
    for body in [
        r#""type":"set_status","status":"from_the_future""#,
        r#""type":"set_direct_policy","policy":"from_the_future""#,
        r#""type":"create_role","name":"a","color":"from_the_future","parent_id":3"#,
        r#""type":"from_the_future""#,
    ] {
        let frame = format!(r#"{{"request_id":900,{body}}}"#);
        root.raw.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { error, .. } = root.raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage, "{body}");
    }
    let again = Session::open(server.local_addr(), &admin, "root").await;
    assert_eq!(again.server.roles, before.roles);
    assert_eq!(again.direct_policy, root.direct_policy);
    assert_eq!(again.server.users[0].status, Status::Online);

    let mut raw = Raw::open(server.local_addr()).await;
    let auth = r#"{"request_id":1,"type":"auth","status":"from_the_future"}"#;
    raw.send_raw(Message::text(auth)).await;
    let ServerMessage::Error { error, .. } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(error, ErrorCode::MalformedMessage);
    server.shutdown().await;
}
