//! Protocol 9 (T119), against a real server: a version 8 client is
//! refused, and `welcome`, `profile` and `storage` carry the neutral values
//! of the new fields.

mod common;
mod files_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    BlockedIds, CleanupAction, CleanupTarget, ClientMessage, Days, DirectAvailability,
    DirectPolicy, DirectStorage, ErrorCode, FeatureState, PROTOCOL_VERSION, ProfileEvent,
    ProfileRequest, RequestId, ServerFeatures, ServerMessage,
};
use files_common::Session;
use raw_common::{Raw, Received};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// A client speaking version 8 (0.7.0) receives `unsupported_version` with
/// the version of the server, then the connection closes.
#[tokio::test]
async fn version_eight_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 8).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    let server_version = PROTOCOL_VERSION;
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// `welcome` gives no picture, every feature of version 9 enabled, no
/// peer, the policy `everyone` and no blocked member.
#[tokio::test]
async fn welcome_carries_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "alice", PROTOCOL_VERSION)
        .await;
    let Received::Message(message) = raw.receive().await else {
        panic!("welcome expected, connection closed");
    };
    let ServerMessage::Welcome(welcome) = *message else {
        panic!("welcome expected, got {message:?}");
    };
    assert_eq!(welcome.direct_policy, DirectPolicy::Everyone);
    assert_eq!(welcome.blocked, BlockedIds::default());
    assert_eq!(welcome.server.photo, None);
    let features = ServerFeatures {
        // Not served yet (T205).
        playback: FeatureState::Disabled,
        ..ServerFeatures::default()
    };
    assert_eq!(welcome.server.features, features);
    assert!(welcome.server.direct_peers.as_slice().is_empty());
    server.shutdown().await;
}

/// The profile of a member says a direct message is possible.
#[tokio::test]
async fn profiles_say_available() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    for user_id in [bob.user_id, alice.user_id] {
        let request = ClientMessage::Profile(ProfileRequest::FetchProfile { user_id });
        assert_eq!(alice.ask(request).await.0, Ok(()));
        let answer = alice
            .wait_for(|m| matches!(m, ServerMessage::Profile(ProfileEvent::Profile { .. })))
            .await;
        let ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) = answer else {
            unreachable!()
        };
        assert_eq!(profile.direct, DirectAvailability::Available);
    }
    server.shutdown().await;
}

/// The cleanup of the direct messages is served to an admin (T126) and
/// answers `forbidden` to a member; on a new server, `storage` counts
/// nothing for them and no picture of the server.
#[tokio::test]
async fn direct_messages_cleanup_and_storage() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let days = Days::new(30).unwrap();
    let target = CleanupTarget::DirectMessagesOlderThan { days };
    let action = CleanupAction::DirectMessagesOlderThan { days };
    let nothing = disvoice_protocol::CleanupCount::default();
    assert_eq!(storage_common::plan(&mut root, target).await, Ok(nothing));
    assert_eq!(storage_common::apply(&mut root, action).await, Ok(nothing));
    assert_eq!(
        storage_common::plan(&mut alice, target).await,
        Err(ErrorCode::Forbidden)
    );
    let report = storage_common::fetch(&mut root).await.unwrap();
    assert_eq!(report.server_photo_bytes, 0);
    let empty = DirectStorage {
        conversations: 0,
        messages: 0,
        files: 0,
        bytes: 0,
    };
    assert_eq!(report.direct_messages, empty);
    server.shutdown().await;
}
