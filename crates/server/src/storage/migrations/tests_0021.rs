//! Migration 0021 on a database populated in version 20: a preview
//! references its pictures like a file of a message, leaves with its
//! message, and a removed preview keeps its link and its state only.

use rusqlite::Connection;

use super::{migrate, migrate_to};

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// Database in version 20: one user, one channel, two messages, three
/// contents; then migrated.
fn populated_0020() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 20).unwrap();
    connection
        .execute_batch(&format!(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
             INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
             INSERT INTO messages (id, channel_id, author_id, body, created_at)
             VALUES (1, 1, 1, 'https://a.example/', 0), (2, 1, 1, 'https://a.example/', 1);
             INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 2), ('{c}', 1);",
            a = hash('a'),
            b = hash('b'),
            c = hash('c'),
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

/// A direct link to an image of message `message`, its pictures `thumbnail`
/// and `picture`.
fn insert_image(connection: &Connection, message: i64, thumbnail: char, picture: char) {
    connection
        .execute(
            "INSERT INTO link_previews (message_id, state, url, address, host, kind, loaded_at,
                 thumbnail_id, thumbnail_hash, thumbnail_width, thumbnail_height,
                 picture_id, picture_hash, picture_width, picture_height)
             VALUES (?1, 'shown', 'https://a.example/', 'https://a.example/', 'a.example',
                     'image', 5, ?2, ?3, 10, 10, ?4, ?5, 20, 20)",
            rusqlite::params![
                message,
                format!("t{message}"),
                hash(thumbnail),
                format!("p{message}"),
                hash(picture)
            ],
        )
        .unwrap();
}

#[test]
fn pictures_are_referenced_and_leave_with_their_message() {
    let connection = populated_0020();
    insert_image(&connection, 1, 'a', 'b');
    insert_image(&connection, 2, 'a', 'b');
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (2, 2));
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 1));
    connection
        .execute(
            "UPDATE link_previews SET thumbnail_hash = ?1 WHERE message_id = 2",
            [hash('c')],
        )
        .unwrap();
    assert_eq!(
        (refs(&connection, 'a'), refs(&connection, 'c')),
        (0, 1),
        "an update moves the reference"
    );
    connection
        .execute("DELETE FROM channels WHERE id = 1", [])
        .unwrap();
    let left: i64 = connection
        .query_row("SELECT COUNT(*) FROM link_previews", [], |row| row.get(0))
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!((refs(&connection, 'b'), refs(&connection, 'c')), (0, 0));
}

#[test]
fn a_content_that_is_both_pictures_is_counted_once() {
    let connection = populated_0020();
    insert_image(&connection, 1, 'a', 'a');
    assert_eq!(refs(&connection, 'a'), 1);
    connection.execute("DELETE FROM link_previews", []).unwrap();
    assert_eq!(refs(&connection, 'a'), 0);
}

#[test]
fn a_removed_preview_keeps_its_link_and_state_only() {
    let connection = populated_0020();
    let removed = "INSERT INTO link_previews (message_id, state, url) \
                   VALUES (1, 'removed', 'https://a.example/')";
    connection.execute(removed, []).unwrap();
    let with_title = "INSERT INTO link_previews (message_id, state, url, title) \
                      VALUES (2, 'removed', 'https://a.example/', 'x')";
    assert!(connection.execute(with_title, []).is_err());
    let shown_without_address = "INSERT INTO link_previews (message_id, state, url) \
                                 VALUES (2, 'shown', 'https://a.example/')";
    assert!(connection.execute(shown_without_address, []).is_err());
}

#[test]
fn a_page_needs_a_title_and_an_image_its_two_pictures() {
    let connection = populated_0020();
    let page = "INSERT INTO link_previews (message_id, state, url, address, host, kind, \
                loaded_at) VALUES (1, 'shown', 'https://a.example/', 'https://a.example/', \
                'a.example', 'page', 0)";
    assert!(connection.execute(page, []).is_err());
    let image = format!(
        "INSERT INTO link_previews (message_id, state, url, address, host, kind, loaded_at, \
         thumbnail_id, thumbnail_hash, thumbnail_width, thumbnail_height) VALUES (1, 'shown', \
         'https://a.example/', 'https://a.example/', 'a.example', 'image', 0, 't', '{}', 1, 1)",
        hash('a')
    );
    assert!(connection.execute(&image, []).is_err());
    let oversized = format!(
        "INSERT INTO link_previews (message_id, state, url, address, host, kind, loaded_at, \
         title, thumbnail_id, thumbnail_hash, thumbnail_width, thumbnail_height) VALUES (1, \
         'shown', 'https://a.example/', 'https://a.example/', 'a.example', 'page', 0, 'T', 't', \
         '{}', 401, 1)",
        hash('a')
    );
    assert!(connection.execute(&oversized, []).is_err());
}
