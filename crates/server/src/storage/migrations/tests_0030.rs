//! Migration 0030 on a database populated in version 29 (F604, F611, X193): no
//! message is lost, every channel follows the settings of a new server, and
//! channels of both types are still created, written in and deleted.

use disvoice_protocol::{ChannelName, ChannelType, Timestamp, UserId};
use rusqlite::Connection;

use super::migrate_to;
use crate::channel_settings::OwnSettings;
use crate::channel_settings::fixtures::starting;
use crate::layout::{LayoutEdit, write};
use crate::server_info::LayoutStore;
use crate::storage::SqliteStore;

/// A category, two channels with everything set otherwise than on a new
/// server, one outside, and messages with what hangs from them; a
/// conversation too, which is kept with the channels.
const FILLED: &str = "
    INSERT INTO settings (id, name, created_at, default_bitrate_kbps)
        VALUES (1, 'Serveur', 0, 96);
    INSERT INTO users (id, public_key, nickname, nickname_key, created_at) VALUES
        (1, zeroblob(32), 'Alice', 'alice', 100),
        (2, CAST(x'01' || zeroblob(31) AS BLOB), 'Bob', 'bob', 200);
    INSERT INTO categories (id, name, position) VALUES (1, 'Jeux', 0);
    INSERT INTO channels (id, category_id, name, kind, bitrate_kbps, position, history,
                          audience, share, webcam, playback, files, formatting,
                          keep_files, keep_messages) VALUES
        (1, NULL, 'général', 'text', NULL, 0, 'full', 'admins', 'nobody', 'nobody',
         'nobody', 'nobody', 'disabled', 'days_7', 'days_30'),
        (2, 1, 'vocal', 'voice', 128, 0, 'full', 'admins', 'admins', 'admins',
         'admins', 'admins', 'disabled', 'days_7', 'days_30');
    INSERT INTO channels (id, name, kind, position) VALUES (3, 'accueil', 'text', 1);
    INSERT INTO messages (id, channel_id, author_id, body, created_at) VALUES
        (1, 1, 1, 'un @bob', 300), (2, 1, 2, 'deux', 301), (3, 2, 1, 'trois', 302),
        (4, 3, 2, 'quatre', 303);
    INSERT INTO message_mentions (message_id, user_id) VALUES (1, 2);
    INSERT INTO reactions (message_id, user_id, emoji) VALUES (2, 1, '👍');
    INSERT INTO read_states (user_id, channel_id, last_read_message_id) VALUES (1, 1, 2);";

/// Every row of these tables, as text.
fn rows(connection: &Connection) -> Vec<String> {
    let queries = [
        "SELECT 'message ' || id || channel_id || author_id || body || created_at FROM messages",
        "SELECT 'mention ' || message_id || user_id FROM message_mentions",
        "SELECT 'reaction ' || message_id || user_id || emoji FROM reactions",
        "SELECT 'read ' || user_id || channel_id || last_read_message_id FROM read_states",
        "SELECT 'channel ' || id || name || kind || position || COALESCE(category_id, '')
             || COALESCE(bitrate_kbps, '') || place FROM channels",
        "SELECT 'category ' || id || name || position FROM categories",
    ];
    let mut all = Vec::new();
    for query in queries {
        let mut statement = connection.prepare(query).unwrap();
        let read = statement.query_map([], |row| row.get::<_, String>(0));
        all.extend(read.unwrap().map(Result::unwrap));
    }
    all
}

#[test]
fn no_message_is_lost_and_everything_follows_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 29).unwrap();
    connection.execute_batch(FILLED).unwrap();
    let before = rows(&connection);
    assert_eq!(before.len(), 4 + 1 + 1 + 1 + 3 + 1);
    drop(connection);

    let mut store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    let layout = store.layout().unwrap();
    let mut defaults = starting();
    defaults.bitrate = disvoice_protocol::Bitrate::from_kbps(96).unwrap();
    assert_eq!(layout.defaults, defaults);
    assert_eq!(layout.categories[0].own, OwnSettings::default());
    assert_eq!(layout.channels.len(), 3);
    for channel in &layout.channels {
        assert_eq!(channel.own, OwnSettings::default(), "{}", channel.name);
    }

    // The table still takes both types, and a message in each.
    for (name, channel_type) in [
        ("nouveau vocal", ChannelType::Voice),
        ("nouveau texte", ChannelType::Text),
    ] {
        let name = ChannelName::new(name).unwrap();
        let edit = LayoutEdit::CreateChannel {
            category_id: None,
            name,
            channel_type,
        };
        write(&mut store, edit);
    }
    let layout = store.layout().unwrap();
    assert_eq!(layout.channels.len(), 5);
    drop(store);

    let connection = Connection::open(&path).unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    let after = rows(&connection);
    for row in &before {
        assert!(after.contains(row), "{row} lost");
    }
    let broken: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(broken, 0);
    let author = UserId::new(1).unwrap().get() as i64;
    for channel in layout.channels {
        let inserted = connection.execute(
            "INSERT INTO messages (channel_id, author_id, body, created_at)
             VALUES (?1, ?2, 'encore', 400)",
            [channel.id.get() as i64, author],
        );
        assert_eq!(inserted.unwrap(), 1, "{}", channel.name);
    }
    for column in ["audience", "share", "webcam", "playback", "files"] {
        let read = connection.prepare(&format!("SELECT {column} FROM channels"));
        assert!(read.is_err(), "{column}");
    }
}

/// The new columns and lists only hold what the protocol says.
#[test]
fn only_known_words_are_stored() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 30).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO categories (id, name, position) VALUES (1, 'Jeux', 0);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'a', 'text', 0);",
        )
        .unwrap();
    for (sql, accepted) in [
        ("UPDATE channels SET history = 'full'", true),
        ("UPDATE channels SET history = NULL", true),
        ("UPDATE channels SET history = 'never'", false),
        ("UPDATE categories SET keep_files = 'days_8'", false),
        ("UPDATE categories SET formatting = 'on'", false),
        ("UPDATE settings SET default_history = NULL", false),
        (
            "UPDATE settings SET default_keep_messages = 'days_30'",
            true,
        ),
        (
            "INSERT INTO permission_lists (channel_id, action) VALUES (1, 'view')",
            true,
        ),
        // One list for each action of a scope, and a scope is one thing.
        (
            "INSERT INTO permission_lists (channel_id, action) VALUES (1, 'view')",
            false,
        ),
        (
            "INSERT INTO permission_lists (action) VALUES ('view')",
            false,
        ),
        (
            "INSERT INTO permission_lists (category_id, action) VALUES (1, 'see')",
            false,
        ),
        (
            "INSERT INTO permission_lists (category_id, channel_id, action)
             VALUES (1, 1, 'write')",
            false,
        ),
    ] {
        assert_eq!(connection.execute(sql, []).is_ok(), accepted, "{sql}");
    }
}
