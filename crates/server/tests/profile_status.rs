//! Status of a session (T106, F284 to F287), against a real server: each
//! change seen by a third session, a session opened invisible, a status
//! forgotten with its session.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config};
use disvoice_protocol::{ServerMessage, Status};
use files_common::Session;
use profile_common::{
    GENERAL, disconnected, fence, fetch_profile, is_connected, known, member_count_in, presences,
    set_status, status_changed,
};
use storage_common::start_server;

/// Each change of status is seen by a third session as what it shows;
/// the same status again says nothing, and the session itself hears
/// nothing of its own status.
#[tokio::test]
async fn each_status_change_is_seen_by_a_third() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let bob_id = bob.user_id;
    alice
        .wait_for(|m| is_connected(m, bob_id, Status::Online))
        .await;
    let steps = [
        (Status::Away, vec![status_changed(bob_id, Status::Away)]),
        (Status::Away, vec![]),
        (
            Status::DoNotDisturb,
            vec![status_changed(bob_id, Status::DoNotDisturb)],
        ),
        (Status::Invisible, vec![disconnected(bob_id)]),
        (Status::Invisible, vec![]),
        (Status::Online, vec![]),
    ];
    for (status, expected) in steps {
        let (answer, before) = set_status(&mut bob, status).await;
        assert_eq!(answer, Ok(()), "{status:?}");
        assert!(presences(&before).is_empty(), "{status:?}: {before:?}");
        let seen = fence(&mut bob, &mut [&mut alice]).await;
        if status == Status::Online {
            // Back from invisible: announced again, with its status.
            let back = presences(&seen[0]);
            assert_eq!(back.len(), 1, "{back:?}");
            assert!(is_connected(&back[0], bob_id, Status::Online), "{back:?}");
        } else {
            assert_eq!(presences(&seen[0]), expected, "{status:?}");
        }
    }
    server.shutdown().await;
}

/// The first session of an identity, opened invisible: nobody is told it
/// arrived, admin included; only the number of members goes up (S12). It
/// sees itself in its `welcome`, the others do not see it in theirs; what
/// it writes is broadcast, without a presence.
#[tokio::test]
async fn a_session_opened_invisible_is_announced_to_nobody() {
    let data = tempfile::tempdir().unwrap();
    let (first_admin, second_admin) = (Client::new(), Client::new());
    let admins = format!(
        "admins = [\"{}\", \"{}\"]\n{GENERAL}",
        first_admin.identity.public_key().to_hex(),
        second_admin.identity.public_key().to_hex()
    );
    let (server, _clock) = start_server(config(&admins), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &first_admin, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    // Carol's arrival: `user_connected`, then the number of members.
    admin.wait_for(|m| member_count_in(m).is_some()).await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    let own = bob.server.users.iter().find(|user| user.user_id == bob_id);
    assert_eq!(own.map(|user| user.status), Some(Status::Invisible));
    assert_eq!(known(bob.server.member_count), 3);

    let seen = fence(&mut bob, &mut [&mut carol, &mut admin]).await;
    for messages in &seen {
        assert!(presences(messages).is_empty(), "{messages:?}");
        let counts: Vec<u64> = messages
            .iter()
            .filter_map(member_count_in)
            .map(|count| count.get())
            .collect();
        assert_eq!(counts, [3], "{messages:?}");
        assert!(matches!(
            messages.last(),
            Some(ServerMessage::MessageCreated { message }) if message.author_id == bob_id
        ));
    }

    let late_admin = Session::open(address, &second_admin, "admin2").await;
    let late_member = Session::open(address, &Client::new(), "dave").await;
    for late in [&late_admin, &late_member] {
        let listed = late.server.users.iter().any(|user| user.user_id == bob_id);
        assert!(!listed, "{:?}", late.server.users);
    }
    server.shutdown().await;
}

/// A status lives with its session: after a disconnection, the next session
/// starts from the status of its `auth`.
#[tokio::test]
async fn a_status_is_forgotten_after_the_session() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    for chosen in [Status::Away, Status::DoNotDisturb, Status::Invisible] {
        let mut bob = Session::open(address, &bob_client, "bob").await;
        let bob_id = bob.user_id;
        alice
            .wait_for(|m| is_connected(m, bob_id, Status::Online))
            .await;
        assert_eq!(set_status(&mut bob, chosen).await.0, Ok(()));
        drop(bob);
        alice.wait_for(|m| *m == disconnected(bob_id)).await;
        let bob = Session::open(address, &bob_client, "bob").await;
        let back = alice
            .wait_for(|m| matches!(m, ServerMessage::UserConnected { .. }))
            .await;
        assert!(is_connected(&back, bob_id, Status::Online), "{back:?}");
        let profile = fetch_profile(&mut alice, bob_id).await.unwrap();
        assert_eq!(profile.status, Some(Status::Online), "after {chosen:?}");
        drop(bob);
        alice.wait_for(|m| *m == disconnected(bob_id)).await;
    }
    server.shutdown().await;
}

/// A session that replaces a visible one is announced from what the others
/// saw: nothing for the same status shown, `status_changed` for another.
#[tokio::test]
async fn a_replacing_session_says_only_what_changed() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let first = Session::open(address, &bob_client, "bob").await;
    let bob_id = first.user_id;
    alice
        .wait_for(|m| is_connected(m, bob_id, Status::Online))
        .await;
    let steps = [
        (Status::Online, vec![]),
        (Status::Away, vec![status_changed(bob_id, Status::Away)]),
        (Status::Invisible, vec![disconnected(bob_id)]),
    ];
    let mut old = first;
    for (status, expected) in steps {
        let mut new = Session::open_as(address, &bob_client.twin(), "bob", status).await;
        drop(old);
        let seen = fence(&mut new, &mut [&mut alice]).await;
        assert_eq!(presences(&seen[0]), expected, "{status:?}");
        old = new;
    }
    server.shutdown().await;
}
