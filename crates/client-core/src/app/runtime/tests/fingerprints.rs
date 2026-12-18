//! Pinned fingerprints (F132) that the disk has not received yet: kept by
//! an identity import, written before the client quits.

use super::{Client, server, server_on};
use crate::address::ServerAddress;
use crate::app::view::{AppView, ModalView};
use crate::known_servers::{KNOWN_SERVERS_FILE, KnownServers};

fn fingerprint_alert(view: &AppView) -> bool {
    matches!(view.modal, Some(ModalView::Fingerprint(_)))
}

/// F03, F132: the fingerprint pinned before an identity import holds after
/// it, even if the file does not have it yet: the server that comes back
/// with another certificate raises the alert instead of being trusted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_identity_import_keeps_the_pinned_fingerprints() {
    let data = tempfile::tempdir().expect("temporary folder");
    let first = server(data.path()).await;
    let port = first.local_addr().port();
    let mut alice = Client::launch().await;
    alice.add_server(&first, "alice").await;
    let backup = tempfile::tempdir().expect("temporary folder");
    let file = backup.path().join("identity.json");
    super::admin::export_identity(&mut alice, &file).await;
    alice.app.closing().record_visit().await;
    // As if the pinning had not reached the disk yet.
    std::fs::remove_file(alice.dir.path().join(KNOWN_SERVERS_FILE)).expect("known servers file");
    first.shutdown().await;

    super::admin::import_identity(&mut alice, &file).await;
    let other = tempfile::tempdir().expect("temporary folder");
    let impostor = server_on(other.path(), port).await;
    alice.wait("fingerprint alert", fingerprint_alert).await;

    alice.shutdown().await;
    impostor.shutdown().await;
}

/// F132, F167: the fingerprint pinned at the first connection is on the
/// disk once the closing of the client is recorded.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_closing_waits_for_the_pinned_fingerprints() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    alice.app.closing().record_visit().await;
    let known = KnownServers::load(alice.dir.path()).expect("known servers");
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("address");
    assert!(known.pinned(&address).is_some());

    alice.shutdown().await;
    server.shutdown().await;
}
