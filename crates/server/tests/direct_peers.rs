//! `direct_peers` of `welcome` (T126, F373), against a real server: the
//! members by number of messages in our direct message between two, the
//! groups ignored, 200 at most, none while direct messages are disabled.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, apply_edited};
use common::{Client, config_with_admin};
use direct_common::{direct_with, group_with};
use disvoice_protocol::{MAX_DIRECT_PEERS, UserId};
use files_common::Session;
use rusqlite::{Connection, params};
use storage_common::start_server;

const DATABASE_FILE: &str = "disvoice.sqlite";

/// `direct_peers` of a `welcome`: (member, messages).
fn peers(session: &Session) -> Vec<(UserId, u64)> {
    let peers = session.server.direct_peers.as_slice().iter();
    peers
        .map(|peer| (peer.user_id, peer.messages.get()))
        .collect()
}

/// F373: bob, with two messages, comes before carol, with one; the five
/// messages of a group with both change nothing; dave, with a direct
/// message without message, is not a peer; seen from bob, alice is.
/// Disabled, the list is empty.
#[tokio::test]
async fn peers_by_messages_between_two_groups_ignored() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let with_bob = direct_with(&mut alice, bob.user_id).await;
    let with_carol = direct_with(&mut alice, carol.user_id).await;
    direct_with(&mut alice, dave.user_id).await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    alice.send(with_bob, Some("un"), &[]).await.unwrap();
    bob.send(with_bob, Some("deux"), &[]).await.unwrap();
    carol.send(with_carol, Some("trois"), &[]).await.unwrap();
    for _ in 0..5 {
        carol.send(group, Some("groupe"), &[]).await.unwrap();
    }
    drop(alice);
    let alice = Session::open(address, &alice_client, "alice").await;
    assert_eq!(peers(&alice), [(bob.user_id, 2), (carol.user_id, 1)]);
    let eliane = Session::open(address, &Client::new(), "eliane").await;
    assert!(peers(&eliane).is_empty(), "a newcomer has no peer");
    drop(alice);
    apply_edited(&mut root, |toml| {
        toml.replacen("enabled = true", "enabled = false", 1)
    })
    .await;
    let alice = Session::open(address, &alice_client, "alice").await;
    assert!(peers(&alice).is_empty(), "direct messages disabled");
    server.shutdown().await;
}

/// Writes `count` members, each with a direct message with `member`
/// carrying `messages(index)` messages, straight into the database, server
/// stopped.
fn seed_peers(
    data: &std::path::Path,
    member: UserId,
    count: usize,
    messages: impl Fn(usize) -> usize,
) {
    let mut connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    let transaction = connection.transaction().unwrap();
    let member = i64::try_from(member.get()).unwrap();
    for index in 0..count {
        let name = format!("pair{index}");
        transaction
            .execute(
                "INSERT INTO users (public_key, nickname, nickname_key, created_at, last_seen_at)
                 VALUES (randomblob(32), ?1, ?1, 0, 0)",
                [&name],
            )
            .unwrap();
        let peer = transaction.last_insert_rowid();
        let channel = seed_direct(&transaction, member, peer);
        for _ in 0..messages(index) {
            transaction
                .execute(
                    "INSERT INTO messages (channel_id, author_id, body, created_at)
                     VALUES (?1, ?2, 'bonjour', 0)",
                    params![channel, peer],
                )
                .unwrap();
        }
    }
    transaction.commit().unwrap();
}

/// A direct message between `member` and `peer`; its place.
fn seed_direct(transaction: &rusqlite::Transaction<'_>, member: i64, peer: i64) -> i64 {
    transaction
        .execute(
            "INSERT INTO channels (category_id, name, kind, position, place)
             VALUES (NULL, '', 'text', 0, 'direct')",
            [],
        )
        .unwrap();
    let channel = transaction.last_insert_rowid();
    transaction
        .execute(
            "INSERT INTO conversations
                 (channel_id, kind, created_at, last_activity, low_user_id, high_user_id)
             VALUES (?1, 'direct', 0, 0, ?2, ?3)",
            params![channel, member.min(peer), member.max(peer)],
        )
        .unwrap();
    for user in [member, peer] {
        transaction
            .execute(
                "INSERT INTO conversation_members (user_id, channel_id, joined_at)
                 VALUES (?1, ?2, 0)",
                params![user, channel],
            )
            .unwrap();
    }
    channel
}

/// F373: 201 peers give the 200 with the most messages, most first, then
/// by identifier: the last one with a single message is left out.
#[tokio::test]
async fn two_hundred_and_one_peers_give_two_hundred() {
    let data = tempfile::tempdir().unwrap();
    let config = || config_with_admin(&Client::new(), GENERAL);
    let alice_client = Client::new();
    let (server, _clock) = start_server(config(), data.path()).await;
    let alice_id = Session::open(server.local_addr(), &alice_client, "alice")
        .await
        .user_id;
    server.shutdown().await;
    seed_peers(data.path(), alice_id, 201, |index| match index {
        0 => 3,
        1 => 2,
        _ => 1,
    });
    let (server, _clock) = start_server(config(), data.path()).await;
    let alice = Session::open(server.local_addr(), &alice_client, "alice").await;
    let found = peers(&alice);
    assert_eq!(found.len(), MAX_DIRECT_PEERS);
    let counts: Vec<u64> = found.iter().map(|(_, count)| *count).collect();
    assert_eq!(counts[..3], [3, 2, 1]);
    assert!(counts[2..].iter().all(|count| *count == 1));
    let ids: Vec<u64> = found.iter().map(|(user, _)| user.get()).collect();
    assert!(ids[2..].windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
    let first = alice_id.get() + 1;
    assert_eq!(ids[..2], [first, first + 1]);
    assert!(
        !ids.contains(&(first + 200)),
        "the last single message is left out"
    );
    server.shutdown().await;
}
