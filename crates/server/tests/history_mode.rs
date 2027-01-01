//! History per channel (F53–F55, F57): "since arrival" by default,
//! pagination stopped at the floor, full mode, edits of an old
//! message never received, existing channels after the migration of a V1 database.

mod common;
mod policy_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ChannelId, ErrorCode, HistoryMode, HistoryState, MessageId, ServerMessage, SettingValue,
};
use policy_common::{about_message, body, channel_named, collect_until, created_text, post};
use support::rejection;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

fn ids(page: &disvoice_client_core::HistoryPage) -> Vec<MessageId> {
    page.messages.iter().map(|message| message.id).collect()
}

/// F54: a newcomer reads only what was posted after their arrival,
/// on all pages.
#[tokio::test]
async fn newcomer_pages_stop_at_his_arrival() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    for index in 0..60 {
        post(&mut alice, general, &format!("avant {index}")).await;
    }
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    assert_eq!(
        bob.welcome().server.channels[0].history,
        HistoryMode::SinceJoin
    );
    let mut after = Vec::new();
    for index in 0..75 {
        after.push(
            post(&mut alice, general, &format!("après {index}"))
                .await
                .id,
        );
    }
    let first = bob.fetch_history(general, None).await.unwrap();
    assert_eq!(
        (first.messages.len(), first.older),
        (50, HistoryState::More)
    );
    let second = bob
        .fetch_history(general, first.next_before())
        .await
        .unwrap();
    assert_eq!(second.older, HistoryState::Complete);
    let expected: Vec<MessageId> = after[..25].iter().rev().copied().collect();
    assert_eq!(ids(&second), expected);
    // Alice, who arrived first, reads everything.
    let page = alice.fetch_history(general, None).await.unwrap();
    assert_eq!(page.older, HistoryState::More);
    server.shutdown().await;
}

/// F53, F57: an admin switches the channel to full history (a member is
/// refused); the newcomer then reads the old messages.
#[tokio::test]
async fn full_history_is_set_by_an_admin_and_shows_everything() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let general = channel_named(&chief, "général");
    let old = post(&mut chief, general, "ancien").await;
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let refused = bob
        .set_channel_setting(
            general,
            SettingValue::History {
                history: HistoryMode::Full,
            },
        )
        .await;
    assert_eq!(rejection(refused), ErrorCode::Forbidden);
    assert!(
        bob.fetch_history(general, None)
            .await
            .unwrap()
            .messages
            .is_empty()
    );

    chief
        .set_channel_setting(
            general,
            SettingValue::History {
                history: HistoryMode::Full,
            },
        )
        .await
        .unwrap();
    let layout = collect_until(&mut bob, |message| {
        matches!(message, ServerMessage::LayoutChanged { channels, .. }
            if channels[0].history == HistoryMode::Full)
    })
    .await;
    assert!(!layout.is_empty());
    let page = bob.fetch_history(general, None).await.unwrap();
    assert_eq!(ids(&page), [old.id]);
    bob.mark_read(general, old.id).await.unwrap();

    chief
        .set_channel_setting(
            general,
            SettingValue::History {
                history: HistoryMode::SinceJoin,
            },
        )
        .await
        .unwrap();
    assert!(
        bob.fetch_history(general, None)
            .await
            .unwrap()
            .messages
            .is_empty()
    );
    server.shutdown().await;
}

/// F55: the edit and deletion of a message predating
/// the arrival do not reach the newcomer, who can neither mark it read
/// nor delete it, even as admin.
#[tokio::test]
async fn changes_to_an_old_message_never_reach_the_newcomer() {
    let data = tempfile::tempdir().unwrap();
    let late_admin = Client::new();
    let server = start_server(config_with_admin(&late_admin, CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let edited = post(&mut alice, general, "à modifier").await;
    let deleted = post(&mut alice, general, "à supprimer").await;
    let mut bob = late_admin
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();

    alice
        .edit_message(edited.id, body("modifié"))
        .await
        .unwrap();
    alice.delete_message(deleted.id).await.unwrap();
    post(&mut alice, general, "témoin").await;
    let received = collect_until(&mut bob, created_text("témoin")).await;
    for old in [edited.id, deleted.id] {
        let leaks: Vec<_> = received
            .iter()
            .filter(|message| about_message(message, old))
            .collect();
        assert!(leaks.is_empty(), "{leaks:?}");
    }
    let not_found = ErrorCode::NotFound;
    assert_eq!(
        rejection(bob.mark_read(general, edited.id).await),
        not_found
    );
    assert_eq!(rejection(bob.delete_message(edited.id).await), not_found);
    server.shutdown().await;
}

/// Populated V1 database: after the migration, its channels are in "since
/// arrival" and an admin still reads only what followed their creation. The
/// others, who no longer see anything (X193), will read from the day they do.
#[tokio::test]
async fn existing_channels_are_since_join_after_migration() {
    let data = tempfile::tempdir().unwrap();
    let veteran = Client::new();
    let general = write_v1_database(data.path(), &veteran);
    // Migrated, then opened to those who have no role (X193).
    let server = start_server(config(""), data.path()).await;
    server.shutdown().await;
    rusqlite::Connection::open(data.path().join("disvoice.sqlite"))
        .unwrap()
        .execute_batch(
            "INSERT INTO permission_list_roles (list_id, role_id)
             SELECT id, 3 FROM permission_lists WHERE action = 'view'",
        )
        .unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut connection = veteran
        .connect(server.local_addr(), "veteran", None)
        .await
        .unwrap();
    let channel = &connection.welcome().server.channels[0];
    assert_eq!(
        (channel.id, channel.history),
        (general, HistoryMode::SinceJoin)
    );
    let page = connection.fetch_history(general, None).await.unwrap();
    let bodies: Vec<&str> = page
        .messages
        .iter()
        .map(|m| m.content.as_text().unwrap().body_text())
        .collect();
    assert_eq!(bodies, ["après l'arrivée"]);
    let mut newcomer = Client::new()
        .connect(server.local_addr(), "nouveau", None)
        .await
        .unwrap();
    let page = newcomer.fetch_history(general, None).await.unwrap();
    assert!(page.messages.is_empty());
    server.shutdown().await;
}

/// Writes a database in the V1 schema: "ancien" (created at 100) posted at 500 and
/// at 1500; `veteran`, an admin, was created at 1000. Returns the channel.
fn write_v1_database(dir: &std::path::Path, veteran: &Client) -> ChannelId {
    let connection = rusqlite::Connection::open(dir.join("disvoice.sqlite")).unwrap();
    connection
        .execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    connection
        .execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO settings (id, name, created_at) VALUES (1, 'Ancien serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, randomblob(32), 'ancien', 'ancien', 100, 100);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
             INSERT INTO messages (channel_id, author_id, body, created_at)
             VALUES (1, 1, 'avant l''arrivée', 500), (1, 1, 'après l''arrivée', 1500);",
        )
        .unwrap();
    let key = veteran.identity.public_key();
    connection
        .execute(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at,
                                role)
             VALUES (2, ?1, 'veteran', 'veteran', 1000, 1000, 'admin')",
            [key.as_bytes().as_slice()],
        )
        .unwrap();
    ChannelId::new(1).unwrap()
}
