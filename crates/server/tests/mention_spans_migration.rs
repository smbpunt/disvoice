//! Migration 0014 against a real server (T104, F282): a version 13
//! database with mentions written before the V1.7 gets the spans of the
//! mentions already kept, under the current nickname of their user, and
//! nothing else; `message_mentions` does not change.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod support;

use std::path::Path;

use common::settings::open_migrated;
use common::{Client, config, start_server};
use disvoice_protocol::{
    ChatMessage, ClientMessage, History, HistoryAnchor, MentionSet, MentionedUsers, ServerMessage,
    UserId,
};
use files_common::Session;
use profile_common::GENERAL;
use rusqlite::{Connection, params};

/// Database file in the data folder of the server.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Takes a database back before migration 0030.
const BEFORE_0030: &str = include_str!("common/before_0030.sql");

/// Takes a database back to version 13, the last migration (0026) first, once
/// back before 0030.
const DOWNGRADE: &str = "DROP TABLE role_rights;
     DROP TABLE role_holders;
     DROP TABLE roles;
     CREATE TABLE admin_keys (public_key BLOB PRIMARY KEY, added_at INTEGER NOT NULL);
     DROP TABLE playback_notes;
     ALTER TABLE settings DROP COLUMN companion_key;
     ALTER TABLE settings DROP COLUMN playback_enabled;
     DROP TABLE server_theme;
     ALTER TABLE settings DROP COLUMN webcam_max_bitrate_kbps;
     ALTER TABLE settings DROP COLUMN webcam_max_definition;
     ALTER TABLE settings DROP COLUMN webcams_per_channel;
     ALTER TABLE settings DROP COLUMN share_max_frame_rate;
     ALTER TABLE settings DROP COLUMN share_max_definition;
     ALTER TABLE settings DROP COLUMN priority_attenuation_percent;
     DROP TABLE link_preview_domains;
     ALTER TABLE settings DROP COLUMN link_previews;
     DROP TABLE link_previews;
     DROP TRIGGER settings_after_photo;
     ALTER TABLE settings DROP COLUMN photo_size;
     ALTER TABLE settings DROP COLUMN photo_id;
     ALTER TABLE settings DROP COLUMN photo;
     ALTER TABLE settings DROP COLUMN server_photo;
     ALTER TABLE settings DROP COLUMN direct_keep;
     DROP TABLE blocks;
     ALTER TABLE users DROP COLUMN direct_policy;
     ALTER TABLE settings DROP COLUMN direct_messages;
     ALTER TABLE settings DROP COLUMN direct_groups;
     DROP TABLE conversation_members;
     DROP TABLE conversations;
     DROP INDEX channels_in_layout;
     ALTER TABLE channels DROP COLUMN place;
     DROP TRIGGER users_after_avatar;
     DROP INDEX users_by_avatar_id;
     DROP INDEX users_by_avatar;
     ALTER TABLE users DROP COLUMN avatar_size;
     ALTER TABLE users DROP COLUMN avatar_id;
     ALTER TABLE users DROP COLUMN avatar;
     DROP TABLE profile_links;
     ALTER TABLE users DROP COLUMN tagline;
     ALTER TABLE settings DROP COLUMN profile_photos;
     ALTER TABLE settings DROP COLUMN profile_links;
     ALTER TABLE settings DROP COLUMN profile_taglines;
     DROP TABLE mention_spans;
     PRAGMA user_version = 13;";

/// Brings the database back to version 13 (before the mention spans, the
/// profile parts of migration 0015, the pictures of migration 0016, the
/// conversations of migration 0017, the blocks of migration 0018 and
/// the retention of the direct messages of migration 0019, the picture of
/// the server of migration 0020 and the link previews of migration 0021)
/// and
/// writes messages and their kept mentions without going through the
/// server, like a V1.6 database in use. `messages`: (text, mentioned
/// users).
fn downgrade_and_fill(data: &Path, author: UserId, channel: u64, messages: &[(&str, &[UserId])]) {
    let connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    connection.execute_batch(BEFORE_0030).unwrap();
    connection.execute_batch(DOWNGRADE).unwrap();
    for (text, mentioned) in messages {
        connection
            .execute(
                "INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (?1, ?2, ?3, 0)",
                params![sql(channel), sql(author.get()), text],
            )
            .unwrap();
        let id = connection.last_insert_rowid();
        for user in *mentioned {
            connection
                .execute(
                    "INSERT INTO message_mentions (message_id, user_id) VALUES (?1, ?2)",
                    params![id, sql(user.get())],
                )
                .unwrap();
        }
    }
}

fn sql(value: u64) -> i64 {
    i64::try_from(value).unwrap()
}

/// Logs in each nickname once and returns their identities.
async fn members(server: std::net::SocketAddr, names: &[&str]) -> Vec<UserId> {
    let mut ids = Vec::new();
    for name in names {
        ids.push(Session::open(server, &Client::new(), name).await.user_id);
    }
    ids
}

fn users(ids: &[UserId]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.to_vec()).unwrap(),
    }
}

/// Spans as (start, length, user, nickname).
fn spans(message: &ChatMessage) -> Vec<(u64, u64, UserId, &str)> {
    let list = message
        .content
        .as_text()
        .unwrap()
        .mention_spans()
        .as_slice();
    list.iter()
        .map(|s| {
            (
                s.start.get(),
                s.length.get(),
                s.user_id,
                s.nickname.as_str(),
            )
        })
        .collect()
}

/// bob is mentioned twice under his nickname: two spans. caroline was
/// mentioned as « carol » before a rename: no span. erin was mentioned as
/// « carol », a nickname she left and that a third member took since: no
/// span, for either. dave was named without being a mention: no span.
/// `@ab @cd`, which mentioned « ab @cd » and « cd » before the V1.7, gets
/// one span, to the first, and stays readable.
#[tokio::test]
async fn kept_mentions_get_spans_and_nothing_else() {
    let data = tempfile::tempdir().unwrap();
    let alice_client = Client::new();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice = Session::open(address, &alice_client, "alice").await;
    let (author, channel) = (alice.user_id, alice.channel("général"));
    drop(alice);
    let names = ["bob", "caroline", "erin", "carol", "dave", "ab @cd", "cd"];
    let ids = members(address, &names).await;
    let (bob, caroline, erin) = (ids[0], ids[1], ids[2]);
    let (long, short) = (ids[5], ids[6]);
    server.shutdown().await;
    let existing: [(&str, &[UserId]); 5] = [
        ("🎉 @bob et @Bob", &[bob]),
        ("@carol tu viens ?", &[caroline]),
        ("@carol ou pas", &[erin]),
        ("@dave ici", &[]),
        ("@ab @cd", &[long, short]),
    ];
    downgrade_and_fill(data.path(), author, channel.get(), &existing);

    let server = start_server(config(GENERAL), data.path()).await;
    open_migrated(&server, channel).await;
    let mut alice = Session::open(server.local_addr(), &alice_client, "alice").await;
    let request = ClientMessage::FetchHistory {
        channel_id: channel,
        anchor: HistoryAnchor::Latest,
    };
    alice.ask(request).await.0.unwrap();
    let ServerMessage::History(History { mut messages, .. }) = alice
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await
    else {
        unreachable!()
    };
    messages.reverse();
    assert_eq!(
        spans(&messages[0]),
        [(2, 4, bob, "bob"), (10, 4, bob, "bob")]
    );
    assert!(messages[1..4].iter().all(|m| spans(m).is_empty()));
    assert_eq!(spans(&messages[4]), [(0, 7, long, "ab @cd")]);
    let kept: Vec<MentionSet> = messages.iter().map(|m| m.mentions.clone()).collect();
    let expected = [
        users(&[bob]),
        users(&[caroline]),
        users(&[erin]),
        users(&[]),
        users(&[long, short]),
    ];
    assert_eq!(kept, expected);
    server.shutdown().await;
}
