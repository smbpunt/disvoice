//! Status sent in `auth` (F287, S11), seen by someone connected directly
//! before Alice comes back: a server added during an automatic absence, a
//! reconnection during an automatic absence, an Invisible member who
//! reconnects. After each one Alice chooses "Do not disturb": what the
//! observer sees first after that tells whether `auth` carried another
//! status, followed by a `set_status`.

use disvoice_protocol::Status;

use super::presence::{active, alice_and_bob, choose, reading, status_of};
use super::{Client, server, shown};
use crate::app::intent::Intent;
use crate::presence::{FakeIdle, SessionState};
use crate::test_gate::Gate;
use crate::test_observer::{Observer, Seen};

/// F287, S11: a server added during an automatic absence receives "Away"
/// in `auth`: its members see Alice arrive "Away", never "Online".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_added_while_away_gets_away_in_auth() {
    let (one_data, two_data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let one = server(one_data.path()).await;
    let two = server(two_data.path()).await;
    let idle = FakeIdle::new(active());
    let (mut alice, mut bob) = alice_and_bob(&one, idle.clone()).await;
    idle.set(reading(3_600, SessionState::Active));
    bob.wait("alice away", |view| {
        status_of(view, "alice") == Some(Status::Away)
    })
    .await;

    let mut observer = Observer::connect(&two, "alice").await;
    alice.add_server(&two, "alice").await;
    assert_eq!(observer.next().await, Seen::Connected(Status::Away));
    choose(&alice, Status::DoNotDisturb);

    assert_eq!(observer.next().await, Seen::Changed(Status::DoNotDisturb));

    alice.shutdown().await;
    bob.shutdown().await;
    one.shutdown().await;
    two.shutdown().await;
}

/// Cuts Alice's connection at the gate, waits for her to see it lost, then
/// lets her reconnect.
async fn cut_and_reconnect(gate: &Gate, alice: &mut Client, status: Status) {
    gate.close();
    alice
        .wait("alice reconnecting", |view| {
            shown(view).is_some_and(|server| server.banner.is_some())
        })
        .await;
    gate.open();
    alice
        .wait("alice reconnected", |view| {
            shown(view).is_some_and(|server| server.banner.is_none())
                && status_of(view, "alice") == Some(status)
        })
        .await;
}

/// F287, S11: a reconnection during an automatic absence sends "Away" in
/// `auth`: the observer sees her come back "Away", then only the status
/// she chooses afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reconnection_while_away_sends_away_in_auth() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let gate = Gate::start(server.local_addr(), true).await;
    let mut observer = Observer::connect(&server, "alice").await;
    let idle = FakeIdle::new(active());
    let mut alice = Client::launch_idle(idle.clone()).await;
    alice.add_server_at(gate.port(), "alice").await;
    assert_eq!(observer.next().await, Seen::Connected(Status::Online));
    idle.set(reading(3_600, SessionState::Active));
    assert_eq!(observer.next().await, Seen::Changed(Status::Away));

    cut_and_reconnect(&gate, &mut alice, Status::Away).await;
    assert_eq!(observer.next().await, Seen::Disconnected);
    assert_eq!(observer.next().await, Seen::Connected(Status::Away));
    choose(&alice, Status::DoNotDisturb);
    assert_eq!(observer.next().await, Seen::Changed(Status::DoNotDisturb));

    alice.shutdown().await;
    server.shutdown().await;
}

/// F287: an Invisible member who reconnects is never seen: the observer
/// sees her again only when she chooses "Do not disturb".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invisible_member_reconnects_unseen() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let gate = Gate::start(server.local_addr(), true).await;
    let mut observer = Observer::connect(&server, "alice").await;
    let mut alice = Client::launch_idle(FakeIdle::new(active())).await;
    alice.add_server_at(gate.port(), "alice").await;
    assert_eq!(observer.next().await, Seen::Connected(Status::Online));
    choose(&alice, Status::Invisible);
    assert_eq!(observer.next().await, Seen::Disconnected);

    cut_and_reconnect(&gate, &mut alice, Status::Invisible).await;
    choose(&alice, Status::DoNotDisturb);
    assert_eq!(observer.next().await, Seen::Connected(Status::DoNotDisturb));

    alice.shutdown().await;
    server.shutdown().await;
}

/// F03, F287: an identity imported while Invisible reconnects every server
/// Invisible: the observer, already there, sees nothing until she chooses
/// "Do not disturb".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_identity_imported_while_invisible_stays_unseen() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut observer = Observer::connect(&server, "alice").await;
    let mut alice = Client::launch_idle(FakeIdle::new(active())).await;
    alice.add_server(&server, "alice").await;
    assert_eq!(observer.next().await, Seen::Connected(Status::Online));
    let backup = tempfile::tempdir().expect("temporary folder");
    let file = backup.path().join("identity.json");
    super::admin::export_identity(&mut alice, &file).await;
    choose(&alice, Status::Invisible);
    assert_eq!(observer.next().await, Seen::Disconnected);

    super::admin::import_identity(&mut alice, &file).await;
    alice.send(Intent::Cancel);
    let view = alice
        .wait("server listed", |view| !view.servers.is_empty())
        .await;
    alice.send(Intent::SelectServer(view.servers[0].id));
    alice
        .wait("alice reconnected invisible", |view| {
            shown(view).is_some_and(|server| server.banner.is_none())
                && status_of(view, "alice") == Some(Status::Invisible)
        })
        .await;
    choose(&alice, Status::DoNotDisturb);
    assert_eq!(observer.next().await, Seen::Connected(Status::DoNotDisturb));

    alice.shutdown().await;
    server.shutdown().await;
}
