//! Migration 0011 on a database populated in version 10: the library is
//! enabled, a pending upload gives its references back, and a GIF of the
//! library holds its contents only while it is not removed.

use rusqlite::Connection;

use super::{migrate, migrate_to};

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// Database in version 10: one user, one channel, two contents, one pending
/// upload holding both.
fn populated_0010() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 10).unwrap();
    connection
        .execute_batch(&format!(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0);
             INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 2);
             INSERT INTO uploads (user_id, session, channel_id, name, size, format, width,
                                  height, thumbnail_size, expires_at)
             VALUES (1, 1, 1, 'a.gif', 3, 'gif', 4, 4, 2, 99);
             UPDATE uploads SET file_hash = '{a}', thumbnail_hash = '{b}';",
            a = hash('a'),
            b = hash('b')
        ))
        .unwrap();
    migrate(&mut connection).unwrap();
    connection
}

fn refs(connection: &Connection, letter: char) -> i64 {
    connection
        .query_row(
            "SELECT refs FROM blobs WHERE hash = ?1",
            [hash(letter)],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn the_library_is_enabled_and_uploads_are_emptied() {
    let connection = populated_0010();
    let state: String = connection
        .query_row("SELECT gif_library FROM settings", [], |row| row.get(0))
        .unwrap();
    assert_eq!(state, "enabled");
    assert!(
        connection
            .execute("UPDATE settings SET gif_library = 'off'", [])
            .is_err()
    );
    let pending: i64 = connection
        .query_row("SELECT COUNT(*) FROM uploads", [], |row| row.get(0))
        .unwrap();
    assert_eq!(pending, 0);
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 0));
    // An upload for the library has no channel.
    connection
        .execute(
            "INSERT INTO uploads (user_id, session, target, channel_id, name, size, expires_at)
             VALUES (1, 1, 'gif_library', NULL, 'b.gif', 3, 99)",
            [],
        )
        .unwrap();
}

#[test]
fn a_gif_holds_its_contents_until_removed() {
    let connection = populated_0010();
    connection
        .execute(
            "INSERT INTO gifs (public_id, name, hash, thumbnail, size, width, height)
             VALUES (?1, 'chat', ?2, ?3, 3, 4, 4)",
            [&"0".repeat(32), &hash('a'), &hash('b')],
        )
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 1));
    connection
        .execute("UPDATE gifs SET removed = 1", [])
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 0));
    connection
        .execute("UPDATE gifs SET removed = 0", [])
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 1));
    // One entry per content.
    let twice = connection.execute(
        "INSERT INTO gifs (public_id, name, hash, thumbnail, size, width, height)
         VALUES (?1, 'chien', ?2, ?3, 3, 4, 4)",
        [&"1".repeat(32), &hash('a'), &hash('b')],
    );
    assert!(twice.is_err());
}
