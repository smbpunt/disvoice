//! Handshake refusals and unreadable frames, against a real
//! server and by a raw client: `unsupported_version`, `auth_required`,
//! `authentication_failed`, `handshake_timeout`, `malformed_message` and
//! `already_authenticated`, which `client-core` never causes.

mod common;
mod raw_common;

use std::time::Duration;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, RequestId, ServerMessage,
    Signature,
};
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// Error received, then closing of the connection.
async fn refused_then_closed(raw: &mut Raw) -> (Option<RequestId>, ErrorCode) {
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert!(
        matches!(raw.receive().await, Received::Closed),
        "connection closed after a handshake refusal"
    );
    (request_id, error)
}

/// F623: a client under the minimum receives `unsupported_version` with the
/// version of the server.
#[tokio::test]
async fn an_older_protocol_version_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(
        &Client::new().identity,
        "ancien",
        OLDEST_PROTOCOL_VERSION - 1,
    )
    .await;
    let refused = refused_then_closed(&mut raw).await;
    let expected = ErrorCode::UnsupportedVersion {
        server_version: PROTOCOL_VERSION,
    };
    assert_eq!(refused, (Some(RequestId(1)), expected));
    server.shutdown().await;
}

/// Before authentication, only `auth` is accepted.
#[tokio::test]
async fn a_request_before_auth_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.send(7, ClientMessage::LeaveVoice).await;
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(refused, (Some(RequestId(7)), ErrorCode::AuthRequired));
    server.shutdown().await;
}

/// A signature that does not answer the challenge is refused.
#[tokio::test]
async fn a_wrong_signature_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    let forged = Signature::from_bytes([1; 64]);
    raw.auth_signed(
        &Client::new().identity,
        "faussaire",
        PROTOCOL_VERSION,
        forged,
    )
    .await;
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(
        refused,
        (Some(RequestId(1)), ErrorCode::AuthenticationFailed)
    );
    server.shutdown().await;
}

/// Without an answer to the challenge within 10 seconds, the server answers
/// `handshake_timeout` and closes.
#[tokio::test]
async fn silence_after_hello_times_out() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    let started = std::time::Instant::now();
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(refused, (None, ErrorCode::HandshakeTimeout));
    assert!(started.elapsed() >= Duration::from_secs(9), "10 s delay");
    server.shutdown().await;
}

/// An unreadable frame before authentication: `malformed_message`, with its
/// request number if it can be read, then closing.
#[tokio::test]
async fn an_unreadable_frame_before_auth_is_malformed() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.send_raw(Message::text("{\"type\": \"auth\"")).await;
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(refused, (None, ErrorCode::MalformedMessage));
    // Readable enough to be answered by its number, and of no other code
    // than what counts against an address (F624).
    for (number, kind) in [(5, "auth"), (6, "from_the_future")] {
        let mut raw = Raw::open(server.local_addr()).await;
        let frame = format!(r#"{{"request_id":{number},"type":"{kind}"}}"#);
        raw.send_raw(Message::text(frame)).await;
        let refused = refused_then_closed(&mut raw).await;
        let expected = (Some(RequestId(number)), ErrorCode::MalformedMessage);
        assert_eq!(refused, expected, "{kind}");
    }
    server.shutdown().await;
}

/// After `welcome`: unreadable JSON, binary frame and out-of-bounds value
/// receive `malformed_message`, an unknown type `unsupported_request`, with the
/// number of the request if it can be read (F624); a second `auth` receives
/// `already_authenticated`. None closes the session, which answers the request
/// that follows.
#[tokio::test]
async fn bad_frames_after_welcome_keep_the_session() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let client = Client::new();
    let mut raw = Raw::open(server.local_addr()).await;
    raw.log_in(&client.identity, "alice").await;
    let frames = [
        (
            Message::text("pas du JSON"),
            None,
            ErrorCode::MalformedMessage,
        ),
        (
            Message::binary(vec![1, 2, 3]),
            None,
            ErrorCode::MalformedMessage,
        ),
        (
            Message::text(r#"{"request_id":3,"type":"from_the_future","x":1}"#),
            Some(RequestId(3)),
            ErrorCode::UnsupportedRequest,
        ),
        (
            Message::text(r#"{"request_id":4,"type":"set_server_name","name":""}"#),
            Some(RequestId(4)),
            ErrorCode::MalformedMessage,
        ),
        (
            Message::text(r#"{"type":"from_the_future"}"#),
            None,
            ErrorCode::UnsupportedRequest,
        ),
    ];
    for (frame, number, expected) in frames {
        raw.send_raw(frame).await;
        let ServerMessage::Error { request_id, error } = raw.error().await else {
            unreachable!()
        };
        assert_eq!((request_id, error), (number, expected));
    }
    raw.auth(&client.identity, "alice", PROTOCOL_VERSION).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(
        (request_id, error),
        (Some(RequestId(1)), ErrorCode::AlreadyAuthenticated)
    );
    // The session still answers.
    raw.send(9, ClientMessage::LeaveVoice).await;
    match raw.receive().await {
        Received::Message(message) => assert_eq!(
            *message,
            ServerMessage::Ack {
                request_id: RequestId(9)
            }
        ),
        Received::Closed => panic!("session closed"),
    }
    server.shutdown().await;
}
