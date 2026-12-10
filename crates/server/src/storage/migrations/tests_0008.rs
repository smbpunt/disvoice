//! Migration 0008 on a database populated in version 7 (T62, reactions and
//! pinned messages): the existing messages are indexed.

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Database in version 7: one user, two channels, four messages including one
/// without word, a reaction and a pin.
fn populated_0007() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 7).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0), (2, 'autre', 'text', NULL, 1);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 1, 1, 'L''ÉTÉ est **épinglé**', 30), (2, 1, 1, '🎉 !', 40),
                    (3, 2, 1, 'Un été au café', 50), (4, 2, 1, 'achat', 60);
             INSERT INTO reactions (message_id, emoji, user_id) VALUES (1, '👍', 1);
             INSERT INTO pins (message_id) VALUES (3);",
        )
        .unwrap();
    connection
}

/// Messages found by a `MATCH` expression, from newest to
/// oldest.
fn found(connection: &Connection, expression: &str) -> Vec<i64> {
    connection
        .prepare("SELECT rowid FROM message_words WHERE message_words MATCH ?1 ORDER BY rowid DESC")
        .unwrap()
        .query_map([expression], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// The existing messages are indexed by their folded words, without row
/// for a message without a word; the rest of the database is kept.
#[test]
fn migration_0008_indexes_existing_messages() {
    let mut connection = populated_0007();
    migrate(&mut connection).unwrap();
    assert_eq!(found(&connection, "\"ete\"*"), [3, 1]);
    assert_eq!(found(&connection, "\"epingl\"*"), [1]);
    assert_eq!(found(&connection, "\"l\"* \"ete\"*"), [1]);
    assert_eq!(found(&connection, "\"chat\"*"), Vec::<i64>::new());
    assert_eq!(found(&connection, "\"ach\"*"), [4]);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM message_words"), 3);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM messages"), 4);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM reactions"), 1);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM pins"), 1);
}

/// Deleting a message, or its channel, removes its words from the index.
#[test]
fn migration_0008_deleted_messages_leave_the_index() {
    let mut connection = populated_0007();
    migrate(&mut connection).unwrap();
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!(found(&connection, "\"ete\"*"), [3]);
    connection
        .execute("DELETE FROM channels WHERE id = 2", [])
        .unwrap();
    assert_eq!(found(&connection, "\"ete\"*"), Vec::<i64>::new());
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM message_words"), 0);
}
