//! Refus de la poignée de main et trames illisibles, contre un vrai
//! serveur et par un client brut : `unsupported_version`, `auth_required`,
//! `authentication_failed`, `handshake_timeout`, `malformed_message` et
//! `already_authenticated`, que `client-core` ne provoque jamais.

mod common;
mod raw_common;

use std::time::Duration;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, PROTOCOL_VERSION, RequestId, ServerMessage, Signature,
};
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

/// Erreur reçue, puis fermeture de la connexion.
async fn refused_then_closed(raw: &mut Raw) -> (Option<RequestId>, ErrorCode) {
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert!(
        matches!(raw.receive().await, Received::Closed),
        "connexion fermée après un refus de la poignée de main"
    );
    (request_id, error)
}

/// Un client en version 1 reçoit `unsupported_version` avec la version du
/// serveur.
#[tokio::test]
async fn an_older_protocol_version_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", PROTOCOL_VERSION - 1)
        .await;
    let refused = refused_then_closed(&mut raw).await;
    let expected = ErrorCode::UnsupportedVersion {
        server_version: PROTOCOL_VERSION,
    };
    assert_eq!(refused, (Some(RequestId(1)), expected));
    server.shutdown().await;
}

/// Avant l'authentification, seul `auth` est accepté.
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

/// Une signature qui ne répond pas au défi est refusée.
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

/// Sans réponse au défi en 10 secondes, le serveur répond
/// `handshake_timeout` et ferme.
#[tokio::test]
async fn silence_after_hello_times_out() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    let started = std::time::Instant::now();
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(refused, (None, ErrorCode::HandshakeTimeout));
    assert!(started.elapsed() >= Duration::from_secs(9), "délai de 10 s");
    server.shutdown().await;
}

/// Une trame illisible avant l'authentification : `malformed_message` sans
/// numéro de requête, puis fermeture.
#[tokio::test]
async fn an_unreadable_frame_before_auth_is_malformed() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.send_raw(Message::text("{\"type\": \"auth\"")).await;
    let refused = refused_then_closed(&mut raw).await;
    assert_eq!(refused, (None, ErrorCode::MalformedMessage));
    server.shutdown().await;
}

/// Après `welcome` : JSON illisible, trame binaire, type inconnu et valeur
/// hors bornes reçoivent `malformed_message` ; un second `auth` reçoit
/// `already_authenticated`. Aucune ne ferme la session.
#[tokio::test]
async fn bad_frames_after_welcome_keep_the_session() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let client = Client::new();
    let mut raw = Raw::open(server.local_addr()).await;
    raw.log_in(&client.identity, "alice").await;
    let frames = [
        Message::text("pas du JSON"),
        Message::binary(vec![1, 2, 3]),
        Message::text("{\"request_id\": 3, \"type\": \"inconnu\"}"),
        Message::text("{\"request_id\": 4, \"type\": \"set_server_name\", \"name\": \"\"}"),
    ];
    for frame in frames {
        raw.send_raw(frame).await;
        let ServerMessage::Error { error, .. } = raw.error().await else {
            unreachable!()
        };
        assert_eq!(error, ErrorCode::MalformedMessage);
    }
    raw.auth(&client.identity, "alice", PROTOCOL_VERSION).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(
        (request_id, error),
        (Some(RequestId(1)), ErrorCode::AlreadyAuthenticated)
    );
    // La session répond toujours.
    raw.send(9, ClientMessage::LeaveVoice).await;
    match raw.receive().await {
        Received::Message(message) => assert_eq!(
            *message,
            ServerMessage::Ack {
                request_id: RequestId(9)
            }
        ),
        Received::Closed => panic!("session fermée"),
    }
    server.shutdown().await;
}
