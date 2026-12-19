//! Migration 0020 on a database populated in version 19: the picture of the
//! server references its content like that of a member, is whole, and an
//! upload may target it with the shape of a picture.

use rusqlite::Connection;

use super::{migrate, migrate_to};

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// Database in version 19: one user, two contents, one pending upload
/// holding the first; then migrated.
fn populated_0019() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 19).unwrap();
    connection
        .execute_batch(&format!(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 2);
             INSERT INTO uploads (user_id, session, target, name, size, format, width, height,
                                  expires_at)
             VALUES (1, 1, 'avatar', 'a.png', 3, 'png', 8, 8, 99);
             UPDATE uploads SET file_hash = '{a}';",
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

fn set_photo(
    connection: &Connection,
    letter: Option<char>,
    id: Option<&str>,
) -> rusqlite::Result<usize> {
    let size = letter.map(|_| 3);
    connection.execute(
        "UPDATE settings SET photo = ?1, photo_id = ?2, photo_size = ?3 WHERE id = 1",
        rusqlite::params![letter.map(hash), id, size],
    )
}

#[test]
fn the_server_starts_without_picture_enabled_and_uploads_are_emptied() {
    let connection = populated_0019();
    let (state, photo): (String, Option<String>) = connection
        .query_row("SELECT server_photo, photo FROM settings", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!((state.as_str(), photo), ("enabled", None));
    let pending: i64 = connection
        .query_row("SELECT COUNT(*) FROM uploads", [], |row| row.get(0))
        .unwrap();
    assert_eq!(pending, 0);
    assert_eq!(refs(&connection, 'a'), 0, "the reference is given back");
}

#[test]
fn the_picture_of_the_server_references_its_content() {
    let connection = populated_0019();
    set_photo(&connection, Some('a'), Some(&"1".repeat(32))).unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 0));
    set_photo(&connection, Some('b'), Some(&"2".repeat(32))).unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 1));
    set_photo(&connection, None, None).unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 0));
}

#[test]
fn the_same_content_set_twice_is_referenced_once() {
    let connection = populated_0019();
    set_photo(&connection, Some('a'), Some(&"1".repeat(32))).unwrap();
    set_photo(&connection, Some('a'), Some(&"2".repeat(32))).unwrap();
    assert_eq!(refs(&connection, 'a'), 1);
}

#[test]
fn the_picture_of_the_server_is_whole() {
    let connection = populated_0019();
    assert!(set_photo(&connection, Some('a'), None).is_err());
    assert!(set_photo(&connection, Some('a'), Some("court")).is_err());
    let large = connection.execute(
        "UPDATE settings SET photo = ?1, photo_id = ?2, photo_size = 262145",
        [hash('a'), "1".repeat(32)],
    );
    assert!(large.is_err());
    let state = connection.execute("UPDATE settings SET server_photo = 'off'", []);
    assert!(state.is_err());
}

#[test]
fn an_upload_may_target_the_picture_of_the_server() {
    let connection = populated_0019();
    let insert = |format: Option<&str>, side: (i64, i64), thumbnail: Option<i64>, size: i64| {
        connection.execute(
            "INSERT INTO uploads (user_id, session, target, name, size, format, width, height,
                                  thumbnail_size, expires_at)
             VALUES (1, 1, 'server_photo', 'a', ?1, ?2, ?3, ?4, ?5, 99)",
            rusqlite::params![
                size,
                format,
                format.map(|_| side.0),
                format.map(|_| side.1),
                thumbnail
            ],
        )
    };
    assert!(insert(Some("webp"), (8, 8), None, 262_144).is_ok());
    assert!(insert(Some("webp"), (8, 8), None, 262_145).is_err());
    assert!(insert(Some("gif"), (8, 8), None, 3).is_err());
    assert!(insert(Some("png"), (8, 9), None, 3).is_err());
    assert!(insert(Some("png"), (8, 8), Some(2), 3).is_err());
    assert!(insert(None, (8, 8), None, 3).is_err());
}
