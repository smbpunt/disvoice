//! Protocol 6 (T77), against a real server: a version 5 client is refused,
//! and `welcome` carries a file token and the default values of the new
//! fields. Its requests are tested by the `files_*`, `storage_*` and
//! `gifs_*` tests.

mod common;
mod raw_common;
mod support;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ChannelAction, ErrorCode, FileLimits, FileToken, GifLibraryState, PROTOCOL_VERSION, RequestId,
    Retention, ServerMessage, StorageAlert, Welcome,
};
use raw_common::{Raw, Received};

/// Logs in raw and returns the token and the snapshot of `welcome`.
async fn welcome(raw: &mut Raw, client: &Client, nickname: &str) -> (FileToken, ServerMessage) {
    raw.auth(&client.identity, nickname, PROTOCOL_VERSION).await;
    let Received::Message(message) = raw.receive().await else {
        panic!("welcome expected, connection closed");
    };
    match *message {
        ServerMessage::Welcome(welcome) => (welcome.file_token, ServerMessage::Welcome(welcome)),
        other => panic!("welcome expected, got {other:?}"),
    }
}

/// A client speaking version 5 or 6 (0.6.0-beta.1 and beta.2) receives
/// `unsupported_version` with the version of the server, then the
/// connection closes.
#[tokio::test]
async fn older_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    for version in [5, 6] {
        let mut raw = Raw::open(server.local_addr()).await;
        raw.auth(&Client::new().identity, "ancien", version).await;
        let ServerMessage::Error { request_id, error } = raw.error().await else {
            unreachable!()
        };
        assert_eq!(request_id, Some(RequestId(1)));
        let server_version = PROTOCOL_VERSION;
        assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
        assert!(matches!(raw.receive().await, Received::Closed));
    }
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
    let ServerMessage::Welcome(Welcome {
        server: snapshot, ..
    }) = message
    else {
        unreachable!()
    };
    assert_eq!(snapshot.file_limits, FileLimits::default());
    assert_eq!(snapshot.gif_library, GifLibraryState::Enabled);
    assert_eq!(snapshot.storage_alert, StorageAlert::None);
    assert!(!snapshot.channels.is_empty());
    for channel in &snapshot.channels {
        assert!(channel.can.contains(ChannelAction::SendFiles));
        assert_eq!(channel.keep_files, Retention::Forever);
        assert_eq!(channel.keep_messages, Retention::Forever);
    }
    server.shutdown().await;
}
