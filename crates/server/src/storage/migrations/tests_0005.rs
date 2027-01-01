//! Migration 0005 on a populated V1.4 database (T59).

use rusqlite::Connection;

use super::migrate_to;

/// Existing channels, text as well as voice, formatted by default (F199);
/// the constraint refuses a value outside the vocabulary; no message is
/// touched.
#[test]
fn migration_0005_on_a_populated_v1_4_database() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 4).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'salon', 'voice', 64, 0), (2, 'général', 'text', NULL, 1);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 2, 1, '**gras**', 30);",
        )
        .unwrap();
    // The settings of the channels leave their columns with 0030.
    migrate_to(&mut connection, 29).unwrap();
    let enabled: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM channels WHERE formatting = 'enabled'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(enabled, 2);
    let body: String = connection
        .query_row("SELECT body FROM messages WHERE id = 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(body, "**gras**");
    assert!(
        connection
            .execute("UPDATE channels SET formatting = 'markdown'", [])
            .is_err()
    );
    assert!(
        connection
            .execute(
                "UPDATE channels SET formatting = 'disabled' WHERE id = 1",
                []
            )
            .is_ok()
    );
}
