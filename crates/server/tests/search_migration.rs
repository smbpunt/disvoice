//! Migration 0008 against a real server: a version 7 database populated
//! with messages is indexed at startup; its messages are found, and
//! the index then follows sends, edits and deletions.

mod common;
mod policy_common;
mod reaction_common;
mod search_common;
mod support;

use std::path::Path;

use common::settings::open_migrated;
use common::{Client, config, start_server};
use policy_common::{channel_named, post};
use reaction_common::CHANNELS;
use rusqlite::{Connection, params};
use search_common::{SERVER, bodies, first_page};

/// Database file in the data folder of the server.
const DATABASE_FILE: &str = "disvoice.sqlite";

/// Takes a database back before migration 0030.
const BEFORE_0030: &str = include_str!("common/before_0030.sql");

/// Takes a database back to version 7, the last migration (0026) first, once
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
     DROP INDEX messages_by_author;
     ALTER TABLE settings DROP COLUMN storage_alert_percent;
     DROP TABLE gifs;
     ALTER TABLE settings DROP COLUMN gif_library;
     DROP INDEX messages_by_channel_date;
     ALTER TABLE channels DROP COLUMN keep_files;
     ALTER TABLE channels DROP COLUMN keep_messages;
     ALTER TABLE settings DROP COLUMN max_file_bytes;
     ALTER TABLE settings DROP COLUMN total_quota_bytes;
     ALTER TABLE settings DROP COLUMN member_quota_bytes;
     DROP TABLE attachments;
     DROP TABLE uploads;
     DROP TABLE blobs;
     ALTER TABLE channels DROP COLUMN files;
     DROP TRIGGER message_words_after_delete;
     DROP TABLE message_words;
     PRAGMA user_version = 7;";

/// Brings the database back to version 7 (before the search index, the
/// files of migration 0009, the storage of migration 0010, the GIF
/// library of migration 0011, the alert threshold of migration 0012, the
/// author index of migration 0013, the mention spans of migration 0014,
/// the profile parts of migration 0015, the pictures of migration 0016,
/// the conversations of migration 0017, the blocks of migration 0018 and
/// the retention of the direct messages of migration 0019 and the
/// picture of the server of migration 0020)
/// and writes into it
/// messages without going through the server, like a V1.5 database in
/// use before T64.
fn downgrade_and_fill(data: &Path, author: i64, channel: i64, bodies: &[&str]) {
    let connection = Connection::open(data.join(DATABASE_FILE)).unwrap();
    connection.execute_batch(BEFORE_0030).unwrap();
    connection.execute_batch(DOWNGRADE).unwrap();
    for body in bodies {
        connection
            .execute(
                "INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (?1, ?2, ?3, 0)",
                params![channel, author, body],
            )
            .unwrap();
    }
}

/// The messages of a 0007 database are found after the migration; the index
/// is then kept up to date (send, edit, deletion).
#[tokio::test]
async fn a_database_migrated_from_0007_is_searchable() {
    let data = tempfile::tempdir().unwrap();
    let alice = Client::new();
    let server = start_server(config(CHANNELS), data.path()).await;
    let session = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let full = channel_named(&session, "complet");
    let author = i64::try_from(session.welcome().user_id.get()).unwrap();
    session.close().await.unwrap();
    server.shutdown().await;
    let existing = ["Été passé au café", "Réunion de rentrée", "🎉 !"];
    let channel = i64::try_from(full.get()).unwrap();
    downgrade_and_fill(data.path(), author, channel, &existing);

    let server = start_server(config(CHANNELS), data.path()).await;
    open_migrated(&server, full).await;
    let mut session = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let (messages, _) = first_page(&mut session, SERVER, "ete cafe").await;
    assert_eq!(bodies(&messages), ["Été passé au café"]);
    let (messages, _) = first_page(&mut session, SERVER, "RENTR").await;
    assert_eq!(bodies(&messages), ["Réunion de rentrée"]);
    let old = messages[0].id;
    let fresh = post(&mut session, full, "rentrée suivante").await.id;
    let (messages, _) = first_page(&mut session, SERVER, "rentree").await;
    assert_eq!(
        bodies(&messages),
        ["rentrée suivante", "Réunion de rentrée"]
    );
    session.delete_message(old).await.unwrap();
    let body = disvoice_protocol::MessageBody::new("autre chose").unwrap();
    session.edit_message(fresh, body).await.unwrap();
    assert!(
        first_page(&mut session, SERVER, "rentree")
            .await
            .0
            .is_empty()
    );
    server.shutdown().await;
}
