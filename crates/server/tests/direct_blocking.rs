//! Blocking a member (T124, F335, F336, F337, F338), against a real
//! server: no group with the blocker; channels unchanged, mentions
//! included; nothing to upload nor typing between them; 100 blocks at
//! most, never oneself; kept across a rename and a restart. What the
//! blocked member sees, frame by frame: `direct_blocking_frames.rs`.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, block, fetch_blocked, unblock};
use common::{Client, config, config_with_admin};
use direct_common::{
    chat_events, create_group, direct_with, group_with, received, typing, typings,
};
use disvoice_protocol::{ErrorCode, ServerMessage, UserId};
use files_common::{Session, file};
use profile_common::rename_self;
use storage_common::start_server;

/// F337: a blocked member can neither create a group with the blocker nor
/// add them, with the same refusal as any other; the blocker hears of
/// nothing.
#[tokio::test]
async fn a_blocked_member_cannot_bring_me_into_a_group() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    let both = [alice.user_id, carol.user_id];
    let created = create_group(&mut bob, &both, None).await.map(|_| ());
    assert_eq!(created, Err(ErrorCode::DirectUnavailable));
    let group = group_with(&mut bob, &[carol.user_id, dave.user_id]).await;
    let added = direct_common::add(&mut bob, group, alice.user_id).await;
    assert_eq!(added, Err(ErrorCode::DirectUnavailable));
    let seen = received(&mut alice).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    server.shutdown().await;
}

/// F335: a block changes nothing in a channel: each still reads the other.
#[tokio::test]
async fn a_block_changes_nothing_in_a_channel() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    let sent = bob.send(general, Some("bonjour"), &[]).await.unwrap();
    let got = alice
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    assert_eq!(got, ServerMessage::MessageCreated { message: sent });
    let sent = alice.send(general, Some("re"), &[]).await.unwrap();
    let got = bob
        .wait_for(
            |m| matches!(m, ServerMessage::MessageCreated { message } if message.id == sent.id),
        )
        .await;
    assert_eq!(got, ServerMessage::MessageCreated { message: sent });
    server.shutdown().await;
}

/// F338: in a channel, the mention by a member I blocked still counts, at
/// the next connection as for anyone.
#[tokio::test]
async fn a_mention_by_a_blocked_member_counts_in_a_channel() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    drop(alice);
    bob.send(general, Some("@alice regarde"), &[])
        .await
        .unwrap();
    let alice = Session::open(address, &alice_client, "alice").await;
    let unread = alice.server.unread.iter().find(|u| u.channel_id == general);
    let unread = unread.expect("the channel counts");
    assert_eq!((unread.count, unread.mentions), (1, 1));
    server.shutdown().await;
}

/// F336: in a direct message between a blocked member and the blocker,
/// neither can begin an upload (`direct_unavailable`), and a `typing`
/// answers `ack` but reaches nobody.
#[tokio::test]
async fn nothing_to_upload_nor_typing_between_blocked_members() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    let refused = Err(ErrorCode::DirectUnavailable);
    for session in [&mut alice, &mut bob] {
        let begun = session.begin(place, file("a.bin", 4)).await.map(|_| ());
        assert_eq!(begun, refused);
        assert_eq!(typing(session, place).await, Ok(()));
    }
    for session in [&mut alice, &mut bob] {
        let seen = received(session).await;
        assert!(typings(&seen).is_empty(), "{seen:?}");
    }
    server.shutdown().await;
}

/// F335: never oneself (`invalid_state`), an unknown member is
/// `not_found`, a second block or an unblock of nobody is an `ack`, and
/// the 101st block is `block_limit_reached`; an admin may be blocked.
#[tokio::test]
async fn blocks_are_bounded() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let me = alice.user_id;
    assert_eq!(block(&mut alice, me).await, Err(ErrorCode::InvalidState));
    let unknown = UserId::new(9_999).unwrap();
    assert_eq!(block(&mut alice, unknown).await, Err(ErrorCode::NotFound));
    assert_eq!(unblock(&mut alice, unknown).await, Ok(()));
    let root = Session::open(address, &admin, "root").await.user_id;
    assert_eq!(block(&mut alice, root).await, Ok(()));
    assert_eq!(block(&mut alice, root).await, Ok(()));
    for index in 1..100 {
        let other = Session::open(address, &Client::new(), &format!("membre{index}")).await;
        assert_eq!(block(&mut alice, other.user_id).await, Ok(()), "{index}");
    }
    let last = Session::open(address, &Client::new(), "dernier")
        .await
        .user_id;
    assert_eq!(
        block(&mut alice, last).await,
        Err(ErrorCode::BlockLimitReached)
    );
    assert_eq!(fetch_blocked(&mut alice).await.len(), 100);
    server.shutdown().await;
}

/// F335: a block follows the identity: kept after the blocked member
/// renames themselves and after a restart, in `welcome` as in
/// `fetch_blocked`, with the nickname of the moment.
#[tokio::test]
async fn a_block_survives_a_rename_and_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let alice_client = Client::new();
    let bob_client = Client::new();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let place = direct_with(&mut bob, alice.user_id).await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    assert_eq!(rename_self(&mut bob, "robert").await.0, Ok(()));
    drop((alice, bob));
    server.shutdown().await;
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "robert").await;
    assert_eq!(alice.blocked.as_slice(), &[bob.user_id]);
    let blocked = fetch_blocked(&mut alice).await;
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].nickname.as_str(), "robert");
    let sent = bob
        .send(place, Some("toujours là ?"), &[])
        .await
        .map(|_| ());
    assert_eq!(sent, Err(ErrorCode::DirectUnavailable));
    server.shutdown().await;
}
