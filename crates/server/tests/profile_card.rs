//! Profile of a member (T102, F277, F307), against a real server: any
//! known member, connected or not, banned or not; its messages counted
//! through the index of the authors.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use std::time::{Duration, Instant};

use common::{Client, config, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanDuration, ClientMessage, ErrorCode, ProfileLinks, ServerMessage, Status, UserId,
};
use files_common::Session;
use profile_common::{GENERAL, fetch_profile};
use rusqlite::{Connection, params};
use storage_common::{START, start_server};

/// Profiles of oneself, of an offline member, of a banned member; an
/// unknown user is `not_found`. Status, tagline, links and picture keep
/// their values of T102.
#[tokio::test]
async fn profiles_of_known_members_connected_or_not() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let carol = Session::open(server.local_addr(), &Client::new(), "carol").await;
    let general = bob.channel("général");
    bob.send(general, Some("un"), &[]).await.unwrap();
    let (bob_id, carol_id) = (bob.user_id, carol.user_id);
    drop(bob);
    alice
        .wait_for(
            |m| matches!(m, ServerMessage::UserDisconnected { user_id } if *user_id == bob_id),
        )
        .await;

    let alice_id = alice.user_id;
    let me = fetch_profile(&mut alice, alice_id).await.unwrap();
    assert_eq!(me.nickname.as_str(), "alice");
    assert_eq!(Role::of(&me.standing), Role::Admin);
    assert_eq!(me.status, Some(Status::Online));
    assert_eq!(me.member_since, START);
    assert_eq!(me.message_count.get(), 0);

    let offline = fetch_profile(&mut alice, bob_id).await.unwrap();
    assert_eq!(offline.user_id, bob_id);
    assert_eq!(offline.nickname.as_str(), "bob");
    assert_eq!(Role::of(&offline.standing), Role::Member);
    assert_eq!(offline.status, None);
    assert_eq!(offline.tagline, None);
    assert_eq!(offline.links, ProfileLinks::default());
    assert_eq!(offline.avatar, None);
    assert_eq!(offline.member_since, START);
    assert_eq!(offline.message_count.get(), 1);

    let ban = ClientMessage::Ban {
        user_id: carol_id,
        duration: BanDuration::Permanent,
    };
    alice.ask(ban).await.0.unwrap();
    let banned = fetch_profile(&mut alice, carol_id).await.unwrap();
    assert_eq!(banned.nickname.as_str(), "carol");
    assert_eq!(banned.status, None);

    let unknown = UserId::new(999).unwrap();
    assert_eq!(
        fetch_profile(&mut alice, unknown).await,
        Err(ErrorCode::NotFound)
    );
    server.shutdown().await;
}

/// The number of messages counts a sent message, and no longer counts a
/// deleted one (F307, C5).
#[tokio::test]
async fn the_message_count_follows_sends_and_deletions() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let general = alice.channel("général");
    let count = |profile: disvoice_protocol::Profile| profile.message_count.get();
    assert_eq!(
        count(fetch_profile(&mut bob, alice.user_id).await.unwrap()),
        0
    );
    let first = alice.send(general, Some("un"), &[]).await.unwrap();
    alice.send(general, Some("deux"), &[]).await.unwrap();
    assert_eq!(
        count(fetch_profile(&mut bob, alice.user_id).await.unwrap()),
        2
    );
    let delete = ClientMessage::DeleteMessage {
        message_id: first.id,
    };
    alice.ask(delete).await.0.unwrap();
    assert_eq!(
        count(fetch_profile(&mut bob, alice.user_id).await.unwrap()),
        1
    );
    server.shutdown().await;
}

/// Database file in the data folder of the server.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Messages written straight into the database, server stopped.
fn fill(data: &std::path::Path, author: UserId, channel: i64, count: usize) {
    let mut connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    let transaction = connection.transaction().unwrap();
    {
        let mut insert = transaction
            .prepare(
                "INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (?1, ?2, 'message', 0)",
            )
            .unwrap();
        let author = i64::try_from(author.get()).unwrap();
        for _ in 0..count {
            insert.execute(params![channel, author]).unwrap();
        }
    }
    transaction.commit().unwrap();
}

/// The profile of an author of 100 000 messages answers in less than
/// 50 ms: the messages are counted by the covering index
/// `messages_by_author`, without reading the rows of `messages`. The first
/// answer warms the database cache and is left out; the median of the next
/// ones is measured, so one slow answer on a shared runner does not fail
/// the test. A full scan of the table is still excluded by the query plan
/// test of `storage/migrations/tests_0013.rs`.
#[tokio::test]
async fn a_profile_with_100_000_messages_answers_in_less_than_50_ms() {
    const MESSAGES: usize = 100_000;
    let data = tempfile::tempdir().unwrap();
    let client = Client::new();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let alice = Session::open(server.local_addr(), &client, "alice").await;
    let (author, channel) = (alice.user_id, alice.channel("général"));
    drop(alice);
    server.shutdown().await;
    fill(
        data.path(),
        author,
        i64::try_from(channel.get()).unwrap(),
        MESSAGES,
    );

    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &client, "alice").await;
    let warm_up = fetch_profile(&mut alice, author).await.unwrap();
    assert_eq!(warm_up.message_count.get(), MESSAGES as u64);
    let mut answers = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        let profile = fetch_profile(&mut alice, author).await.unwrap();
        answers.push(started.elapsed());
        assert_eq!(profile.message_count.get(), MESSAGES as u64);
    }
    answers.sort();
    let median = answers[answers.len() / 2];
    assert!(
        median < Duration::from_millis(50),
        "median answer: {median:?}, all: {answers:?}"
    );
    server.shutdown().await;
}
