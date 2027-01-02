//! Protocol 8 (T101), against a real server: a version 7 client is
//! refused, `welcome` and the messages carry the default values of the new
//! fields. The pictures are tested in `avatars.rs`.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, start_server};
use disvoice_protocol::{
    AuthRequest, ClientFrame, ClientMessage, ErrorCode, FeatureState, Nickname, PROTOCOL_VERSION,
    ProfileFeatures, RequestId, ServerMessage, Status,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// `auth` frame of a version 7 client (0.6.0): no `status`.
fn version_seven_auth(raw: &Raw) -> String {
    let identity = Client::new().identity;
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: ClientMessage::Auth(AuthRequest {
            protocol_version: 7,
            public_key: identity.public_key(),
            nickname: Nickname::new("ancien").unwrap(),
            password: None,
            signature: identity.sign_challenge(&raw.challenge, &raw.certificate),
            status: Status::Online,
        }),
    };
    let mut json = serde_json::to_value(&frame).unwrap();
    json.as_object_mut().unwrap().remove("status");
    json.to_string()
}

/// A client speaking version 7 (0.6.0), whose `auth` has no `status`,
/// receives `unsupported_version` with the version of the server, then the
/// connection closes.
#[tokio::test]
async fn version_seven_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    let frame = version_seven_auth(&raw);
    raw.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    let server_version = PROTOCOL_VERSION;
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// Sends the `auth` of a version 7 client on a new connection; the error.
async fn refuse_version_seven(server: std::net::SocketAddr) -> ErrorCode {
    let mut raw = Raw::open(server).await;
    let frame = version_seven_auth(&raw);
    raw.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { error, .. } = raw.error().await else {
        unreachable!()
    };
    error
}

/// An `auth` of version 7, unreadable in version 8, counts as a failure for
/// the per-IP limit, like `malformed_message` before. A connection that got
/// its `hello` before the address was blocked, then sends such an `auth`,
/// gets `too_many_attempts`, not `unsupported_version`.
#[tokio::test]
async fn version_seven_auth_counts_and_is_blocked() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut waiting = Raw::open(server.local_addr()).await;
    let unsupported = ErrorCode::UnsupportedVersion {
        server_version: PROTOCOL_VERSION,
    };
    for _ in 0..5 {
        assert_eq!(refuse_version_seven(server.local_addr()).await, unsupported);
    }
    let frame = version_seven_auth(&waiting);
    waiting.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { request_id, error } = waiting.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert!(
        matches!(error, ErrorCode::TooManyAttempts { .. }),
        "{error:?}"
    );
    server.shutdown().await;
}

/// `welcome` gives the nickname, the members, every part of the profile
/// enabled, and every user `online` without picture.
#[tokio::test]
async fn welcome_carries_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    assert_eq!(bob.server.member_count.map(|count| count.get()), Some(2));
    assert_eq!(bob.server.profile_features, ProfileFeatures::default());
    assert_eq!(bob.server.profile_features.photos, FeatureState::Enabled);
    assert_eq!(bob.server.users.len(), 2);
    for user in &bob.server.users {
        assert_eq!(user.status, Status::Online);
        assert_eq!(user.avatar, None);
    }
    let me = bob
        .server
        .users
        .iter()
        .find(|user| user.user_id == bob.user_id);
    assert_eq!(me.map(|user| user.nickname.as_str()), Some("bob"));
    drop(alice);
    server.shutdown().await;
}

/// A message of an author without picture carries none; its spans come
/// with T104 (`mention_spans.rs`).
#[tokio::test]
async fn messages_carry_no_picture_by_default() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let _bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let general = alice.channel("général");
    let message = alice.send(general, Some("salut @bob"), &[]).await.unwrap();
    assert_eq!(message.author_avatar, None);
    assert_eq!(
        message
            .content
            .as_text()
            .unwrap()
            .mention_spans()
            .as_slice()
            .len(),
        1
    );
    server.shutdown().await;
}
