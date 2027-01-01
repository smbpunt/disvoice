//! Number of members (T102, F314), against a real server: it goes up at the
//! first connection of an identity, and stays the same at a reconnection
//! and at a ban.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod support;

use common::settings::OPEN_DEFAULTS;
use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{BanDuration, ClientMessage, ErrorCode, ServerMessage};
use files_common::Session;
use profile_common::{GENERAL, fence, known, member_count_in, refused_login};

/// The numbers of `member_count_changed` among these messages.
fn counts(messages: &[ServerMessage]) -> Vec<u64> {
    messages
        .iter()
        .filter_map(member_count_in)
        .map(|count| count.get())
        .collect()
}

#[tokio::test]
async fn the_member_count_follows_first_connections_only() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &admin, "alice").await;
    assert_eq!(known(alice.server.member_count), 1);

    // First connection of an identity: everyone is told, the newcomer reads
    // the number in its `welcome`.
    let bob_client = Client::new();
    let bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(known(bob.server.member_count), 2);
    let message = alice.wait_for(|m| member_count_in(m).is_some()).await;
    assert_eq!(counts(&[message]), [2]);

    // Reconnection: same number, nothing broadcast.
    let bob_id = bob.user_id;
    drop(bob);
    let mut bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(known(bob.server.member_count), 2);
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert!(counts(&seen[0]).is_empty(), "{:?}", seen[0]);

    // Ban: the banned identity still counts.
    let ban = ClientMessage::Ban {
        user_id: bob_id,
        duration: BanDuration::Permanent,
    };
    let (answer, before) = alice.ask(ban).await;
    answer.unwrap();
    assert!(counts(&before).is_empty());
    drop(alice);
    let mut alice = Session::open(address, &admin, "alice").await;
    assert_eq!(known(alice.server.member_count), 2);
    let carol = Session::open(address, &Client::new(), "carol").await;
    assert_eq!(known(carol.server.member_count), 3);
    let message = alice.wait_for(|m| member_count_in(m).is_some()).await;
    assert_eq!(counts(&[message]), [3]);
    server.shutdown().await;
}

/// A new identity refused because the server is full announces nothing;
/// once a place is free and it comes in, the others get the right number,
/// once (F314).
#[tokio::test]
async fn a_refused_newcomer_is_counted_at_its_admission() {
    let data = tempfile::tempdir().unwrap();
    let text = format!(
        "name = \"Serveur de test\"\nmax_users = 2\n{GENERAL}\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}"
    );
    let full = disvoice_server::Config::from_toml(&text).unwrap();
    let server = start_server(full, data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    alice.wait_for(|m| member_count_in(m).is_some()).await;
    let carol = Client::new();
    let error = refused_login(address, &carol, "carol").await;
    assert_eq!(error, ErrorCode::ServerFull);
    let mut bob = bob;
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert!(counts(&seen[0]).is_empty(), "{:?}", seen[0]);

    drop(bob);
    alice
        .wait_for(|m| matches!(m, ServerMessage::UserDisconnected { .. }))
        .await;
    let mut carol = Session::open(address, &carol, "carol").await;
    assert_eq!(known(carol.server.member_count), 3);
    let seen = fence(&mut carol, &mut [&mut alice]).await;
    assert_eq!(counts(&seen[0]), [3]);
    server.shutdown().await;
}
