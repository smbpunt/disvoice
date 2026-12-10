//! Migration 0007 on a database populated in version 6 (T60, replies).

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Database in version 6: two users, two channels, three messages including
/// a reply, mentions and a last read message.
fn populated_0006() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 6).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10),
                    (2, randomblob(32), 'bob', 'bob', 20, 20);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0), (2, 'autre', 'text', NULL, 1);
             INSERT INTO messages (id, channel_id, author_id, body, created_at, reply_to)
             VALUES (1, 1, 1, 'un', 30, NULL), (2, 1, 2, 'deux', 40, 1),
                    (3, 2, 1, 'trois', 50, NULL);
             INSERT INTO message_mentions (message_id, user_id) VALUES (2, 1);
             INSERT INTO read_states (user_id, channel_id, last_read_message_id)
             VALUES (2, 1, 1);",
        )
        .unwrap();
    connection
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// Nothing changes for the existing messages: no reaction, no
/// pin; mentions, replies and last read are kept.
#[test]
fn migration_0007_keeps_a_populated_0006_database() {
    let mut connection = populated_0006();
    migrate(&mut connection).unwrap();
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM messages"), 3);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM reactions"), 0);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM pins"), 0);
    assert_eq!(
        count(&connection, "SELECT reply_to FROM messages WHERE id = 2"),
        1
    );
    assert_eq!(
        count(&connection, "SELECT COUNT(*) FROM message_mentions"),
        1
    );
    assert_eq!(
        count(&connection, "SELECT last_read_message_id FROM read_states"),
        1
    );
}

/// A person puts an emoji at most once; an unknown message does not
/// carry reaction or pin; deleting a message or its channel
/// deletes its reactions and its pin.
#[test]
fn migration_0007_reactions_and_pins_follow_their_message() {
    let mut connection = populated_0006();
    migrate(&mut connection).unwrap();
    let react = "INSERT INTO reactions (message_id, emoji, user_id) VALUES (?1, ?2, ?3)";
    connection.execute(react, (1, "👍", 1)).unwrap();
    connection.execute(react, (1, "👍", 2)).unwrap();
    connection.execute(react, (1, "🎉", 1)).unwrap();
    connection.execute(react, (3, "👍", 2)).unwrap();
    assert!(connection.execute(react, (1, "👍", 1)).is_err());
    assert!(connection.execute(react, (1, "", 1)).is_err());
    assert!(connection.execute(react, (99, "👍", 1)).is_err());
    let pin = "INSERT INTO pins (message_id) VALUES (?1)";
    connection.execute(pin, [1]).unwrap();
    connection.execute(pin, [3]).unwrap();
    assert!(connection.execute(pin, [1]).is_err());
    assert!(connection.execute(pin, [99]).is_err());
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM reactions"), 1);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM pins"), 1);
    connection
        .execute("DELETE FROM channels WHERE id = 2", [])
        .unwrap();
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM reactions"), 0);
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM pins"), 0);
}
