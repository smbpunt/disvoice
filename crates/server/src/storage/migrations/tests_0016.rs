//! Migration 0016 on a database populated in version 15: a pending upload
//! gives its references back, a picture references its content like a file
//! of a message, and the upload of a picture keeps the shape of one.

use rusqlite::Connection;

use super::{migrate, migrate_to};

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// Database in version 15: two users, one channel, two contents, one
/// pending upload holding the first.
fn populated_0015() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 15).unwrap();
    connection
        .execute_batch(&format!(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10),
                    (2, randomblob(32), 'bob', 'bob', 10, 10);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0);
             INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 2);
             INSERT INTO uploads (user_id, session, channel_id, name, size, expires_at)
             VALUES (1, 1, 1, 'a.bin', 3, 99);
             UPDATE uploads SET file_hash = '{a}', file_gif = 0;",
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

fn set_avatar(
    connection: &Connection,
    user: i64,
    letter: char,
    id: &str,
) -> rusqlite::Result<usize> {
    connection.execute(
        "UPDATE users SET avatar = ?2, avatar_id = ?3, avatar_size = 3 WHERE id = ?1",
        rusqlite::params![user, hash(letter), id],
    )
}

#[test]
fn uploads_are_emptied_and_give_their_references_back() {
    let connection = populated_0015();
    let pending: i64 = connection
        .query_row("SELECT COUNT(*) FROM uploads", [], |row| row.get(0))
        .unwrap();
    assert_eq!(pending, 0);
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 0));
    let avatars: i64 = connection
        .query_row("SELECT COUNT(avatar) FROM users", [], |row| row.get(0))
        .unwrap();
    assert_eq!(avatars, 0, "nobody has a picture after the migration");
}

#[test]
fn a_picture_references_its_content() {
    let connection = populated_0015();
    set_avatar(&connection, 1, 'a', &"1".repeat(32)).unwrap();
    set_avatar(&connection, 2, 'a', &"2".repeat(32)).unwrap();
    assert_eq!(refs(&connection, 'a'), 2);
    set_avatar(&connection, 1, 'b', &"3".repeat(32)).unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 1));
    connection
        .execute(
            "UPDATE users SET avatar = NULL, avatar_id = NULL, avatar_size = NULL WHERE id = 2",
            [],
        )
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (0, 1));
}

#[test]
fn a_picture_is_whole_and_its_identifier_unique() {
    let connection = populated_0015();
    set_avatar(&connection, 1, 'a', &"1".repeat(32)).unwrap();
    assert!(set_avatar(&connection, 2, 'b', &"1".repeat(32)).is_err());
    assert!(set_avatar(&connection, 2, 'b', "court").is_err());
    let partial = connection.execute("UPDATE users SET avatar_size = NULL WHERE id = 1", []);
    assert!(partial.is_err());
    let large = connection.execute("UPDATE users SET avatar_size = 262145 WHERE id = 1", []);
    assert!(large.is_err());
}

#[test]
fn an_upload_says_its_target() {
    let connection = populated_0015();
    let insert =
        |target: &str, channel: Option<i64>, format: Option<&str>, thumbnail: Option<i64>| {
            connection.execute(
                "INSERT INTO uploads (user_id, session, target, channel_id, name, size, format,
                                  width, height, thumbnail_size, expires_at)
             VALUES (1, 1, ?1, ?2, 'a', 3, ?3, ?4, ?4, ?5, 99)",
                rusqlite::params![target, channel, format, format.map(|_| 8), thumbnail],
            )
        };
    assert!(insert("channel", Some(1), None, None).is_ok());
    assert!(insert("channel", Some(1), Some("png"), Some(2)).is_ok());
    assert!(insert("gif_library", None, Some("gif"), Some(2)).is_ok());
    assert!(insert("avatar", None, Some("webp"), None).is_ok());
    assert!(insert("channel", None, None, None).is_err());
    assert!(insert("avatar", Some(1), Some("png"), None).is_err());
    assert!(insert("avatar", None, Some("gif"), None).is_err());
    assert!(insert("avatar", None, Some("png"), Some(2)).is_err());
    assert!(insert("avatar", None, None, None).is_err());
    assert!(insert("channel", Some(1), Some("png"), None).is_err());
    assert!(insert("ailleurs", None, None, None).is_err());
}
