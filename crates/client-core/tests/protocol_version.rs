//! T119, T141, T153, T166, T197, T204, T237, T257, T267, T283, T289: a client
//! refuses a server whose `hello` announces a version under its minimum, before
//! sending anything, and no other (F623); stopped by the versions, it says which
//! side to update. The server side is in `crates/server/tests/protocol_v18.rs`.

mod other_version;

use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::{
    ConnectError, ConnectRequest, ConnectionStatus, Identity, KnownServers, ManagerOptions,
    Outdated, ServerAddress, ServerEventKind, ServerManager, StopReason, connect,
};
use disvoice_protocol::{ErrorCode, Nickname, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION};
use other_version::{NEW, OLD, OtherVersion, too_old_for_it};

const WAIT: Duration = Duration::from_secs(30);

/// A message of no version, before the real answer.
const FROM_THE_FUTURE: &str = r#"{"type":"from_the_future","user_id":4}"#;
/// Refusal of a server that is full.
const FULL: &str = r#"{"type":"error","request_id":1,"error":{"code":"server_full"}}"#;

fn request(server: &OtherVersion) -> ConnectRequest {
    ConnectRequest {
        address: ServerAddress::new("127.0.0.1", server.address.port()).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    }
}

/// What a client gets from a server of this version, and how many frames it
/// sent.
async fn attempt(protocol_version: u32) -> (Option<ConnectError>, usize) {
    let mut server = OtherVersion::start(protocol_version, &[FROM_THE_FUTURE, FULL]).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    let refused = connect(&request(&server), &identity, &mut known)
        .await
        .err();
    (refused, server.frames().await)
}

#[tokio::test]
async fn a_server_under_the_minimum_is_refused() {
    let outdated = OLDEST_PROTOCOL_VERSION - 1;
    let (refused, sent) = attempt(outdated).await;
    assert!(
        matches!(refused, Some(ConnectError::UnsupportedVersion { server }) if server == outdated),
        "{refused:?}"
    );
    assert_eq!(sent, 0, "no `auth` sent to the old server");
}

/// F623: a newer server gets the `auth`, and its answer counts; F622: what it
/// says before that the client does not know is ignored.
#[tokio::test]
async fn a_newer_server_decides_by_itself() {
    for version in [
        OLDEST_PROTOCOL_VERSION,
        PROTOCOL_VERSION,
        PROTOCOL_VERSION + 1,
    ] {
        let (refused, sent) = attempt(version).await;
        assert!(
            matches!(refused, Some(ConnectError::Rejected(ErrorCode::ServerFull))),
            "{version}: {refused:?}"
        );
        assert_eq!(sent, 1, "{version}");
    }
}

/// Why the manager gives up on a server of this version, which finds this
/// client too old if it gets to read it.
async fn given_up(version: u32) -> StopReason {
    let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let known = KnownServers::load(dir.path()).unwrap();
    let options = ManagerOptions::default();
    let (mut manager, _voice) = ServerManager::new(Arc::new(identity), known, options);
    manager.add_server(request(&server)).unwrap();
    let stopped = async {
        loop {
            let event = manager.next_event().await.unwrap();
            match event.kind {
                ServerEventKind::Status(ConnectionStatus::Stopped(reason)) => return reason,
                ServerEventKind::Status(ConnectionStatus::Reconnecting { .. }) => {
                    panic!("tried again: {event:?}")
                }
                _ => {}
            }
        }
    };
    let reason = tokio::time::timeout(WAIT, stopped).await.unwrap();
    manager.shutdown().await;
    reason
}

/// F623: stopped for good, the manager knows which side is the older one.
#[tokio::test]
async fn the_side_to_update_is_told_apart() {
    for (version, outdated) in [(OLD, Outdated::Server), (NEW, Outdated::Client)] {
        let expected = StopReason::UnsupportedVersion {
            outdated,
            server: version,
        };
        assert_eq!(given_up(version).await, expected);
    }
}
