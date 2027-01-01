//! Migration 0004 on a populated V1.1 database (T23).

use rusqlite::Connection;

use super::migrate_to;

fn count(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// Existing channels shareable by everyone, messages without mention, default
/// bitrate ceiling; the new constraints refuse values
/// outside the vocabulary, and mentions leave with their message.
#[test]
fn migration_0004_on_a_populated_v1_1_database() {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 3).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10),
                    (2, randomblob(32), 'bob', 'bob', 20, 20);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'salon', 'voice', 64, 0), (2, 'général', 'text', NULL, 1);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 2, 1, 'bonjour @bob', 30);",
        )
        .unwrap();
    // The settings of the channels leave their columns with 0030.
    migrate_to(&mut connection, 29).unwrap();
    assert_eq!(
        count(
            &connection,
            "SELECT COUNT(*) FROM channels WHERE share = 'everyone'"
        ),
        2
    );
    assert_eq!(
        count(
            &connection,
            "SELECT mentions_everyone FROM messages WHERE id = 1"
        ),
        0
    );
    assert_eq!(
        count(&connection, "SELECT share_max_bitrate_kbps FROM settings"),
        8000
    );
    assert!(
        connection
            .execute("UPDATE channels SET share = 'tous' WHERE id = 1", [])
            .is_err()
    );
    assert!(
        connection
            .execute("UPDATE settings SET share_max_bitrate_kbps = 50", [])
            .is_err()
    );
    connection
        .execute_batch(
            "INSERT INTO message_mentions (message_id, user_id) VALUES (1, 2);
             INSERT INTO voice_mutes (public_key, muted_at) SELECT public_key, 40 FROM users
             WHERE id = 2;",
        )
        .unwrap();
    assert!(
        connection
            .execute(
                "INSERT INTO message_mentions (message_id, user_id) VALUES (1, 2)",
                []
            )
            .is_err(),
        "a mention is recorded only once"
    );
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!(
        count(&connection, "SELECT COUNT(*) FROM message_mentions"),
        0
    );
    assert_eq!(count(&connection, "SELECT COUNT(*) FROM voice_mutes"), 1);
}
