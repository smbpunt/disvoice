//! Migration 0009 on a database populated in version 8: channels keep their
//! messages and get `files = 'everyone'`; the triggers count the references
//! of each content, cascades included.

use rusqlite::Connection;

use super::migrate_to;

/// Database in version 8: one user, two channels, one message each.
fn populated_0008() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 8).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0), (2, 'autre', 'text', NULL, 1);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 1, 1, 'un', 30), (2, 2, 1, 'deux', 40);",
        )
        .unwrap();
    // The settings of the channels leave their columns with 0030.
    migrate_to(&mut connection, 29).unwrap();
    connection
}

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

fn refs(connection: &Connection, letter: char) -> Option<i64> {
    connection
        .query_row(
            "SELECT refs FROM blobs WHERE hash = ?1",
            [hash(letter)],
            |row| row.get(0),
        )
        .ok()
}

fn attach(connection: &Connection, message: i64, rank: i64, blob: char) {
    connection
        .execute(
            "INSERT INTO attachments (message_id, rank, name, size, blob)
             VALUES (?1, ?2, 'f.bin', 3, ?3)",
            rusqlite::params![message, rank, hash(blob)],
        )
        .unwrap();
}

#[test]
fn existing_channels_accept_files_from_everyone() {
    let connection = populated_0008();
    let files: Vec<String> = connection
        .prepare("SELECT files FROM channels ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(files, ["everyone", "everyone"]);
    let refused = connection.execute("UPDATE channels SET files = 'tous'", []);
    assert!(refused.is_err());
}

#[test]
fn references_follow_uploads_attachments_and_cascades() {
    let connection = populated_0008();
    connection
        .execute_batch(&format!(
            "INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 3);
             INSERT INTO uploads (id, user_id, session, target, channel_id, name, size,
                                  expires_at)
             VALUES (1, 1, 1, 'channel', 1, 'a.bin', 3, 0);
             UPDATE uploads SET file_hash = '{a}' WHERE id = 1;",
            a = hash('a'),
            b = hash('b')
        ))
        .unwrap();
    assert_eq!(refs(&connection, 'a'), Some(1));
    assert_eq!(refs(&connection, 'b'), Some(0));
    // The upload becomes an attachment: the count moves, never through 0.
    attach(&connection, 1, 0, 'a');
    connection
        .execute("DELETE FROM uploads WHERE id = 1", [])
        .unwrap();
    assert_eq!(refs(&connection, 'a'), Some(1));
    attach(&connection, 2, 0, 'a');
    assert_eq!(refs(&connection, 'a'), Some(2));
    // Deleting a message, then a channel, removes their references.
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!(refs(&connection, 'a'), Some(1));
    connection
        .execute("DELETE FROM channels WHERE id = 2", [])
        .unwrap();
    assert_eq!(refs(&connection, 'a'), Some(0));
    assert_eq!(refs(&connection, 'b'), Some(0));
}

#[test]
fn a_referenced_content_stays_in_the_database() {
    let connection = populated_0008();
    connection
        .execute_batch(&format!(
            "INSERT INTO blobs (hash, size) VALUES ('{a}', 3);",
            a = hash('a')
        ))
        .unwrap();
    attach(&connection, 1, 0, 'a');
    let refused = connection.execute("DELETE FROM blobs WHERE hash = ?1", [hash('a')]);
    assert!(refused.is_err());
    // An image needs its thumbnail, a file has none.
    let image = connection.execute(
        "INSERT INTO attachments (message_id, rank, name, size, format, width, height, blob)
         VALUES (1, 1, 'i.png', 3, 'png', 10, 10, ?1)",
        [hash('a')],
    );
    assert!(image.is_err());
}
