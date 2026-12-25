//! Migration 0025 on a database populated in version 24: the pending uploads,
//! the contents and their references go through, the theme of the server is
//! whole and references its background image, and an upload may target it
//! with the shape of a background image.

use rusqlite::{Connection, params};

use super::{latest_version, migrate, migrate_to};

fn hash(letter: char) -> String {
    letter.to_string().repeat(64)
}

/// Every column of `uploads`, in the order of version 24.
const UPLOADS: &str = "SELECT id || '|' || user_id || '|' || session || '|' || target || '|'
    || ifnull(channel_id, '-') || '|' || name || '|' || size || '|' || ifnull(format, '-') || '|'
    || ifnull(width, '-') || '|' || ifnull(height, '-') || '|' || ifnull(thumbnail_size, '-')
    || '|' || ifnull(file_hash, '-') || '|' || ifnull(thumbnail_hash, '-') || '|'
    || ifnull(file_signature, '-') || '|' || expires_at FROM uploads ORDER BY id";

fn uploads(connection: &Connection) -> Vec<String> {
    let mut statement = connection.prepare(UPLOADS).unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<rusqlite::Result<_>>().unwrap()
}

/// Database in version 24: a user, a channel, three contents, one upload of
/// each target; the picture of the server holds `b`.
fn populated_0024() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    let foreign_keys = connection.pragma_update(None, "foreign_keys", true);
    foreign_keys.unwrap();
    migrate_to(&mut connection, 24).unwrap();
    let (a, b, c) = (hash('a'), hash('b'), hash('c'));
    let populate = format!(
        "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
         INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
         VALUES (1, zeroblob(32), 'alice', 'alice', 10, 10);
         INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
         INSERT INTO blobs (hash, size) VALUES ('{a}', 3), ('{b}', 2), ('{c}', 9);
         UPDATE settings SET photo = '{b}', photo_id = '{id}', photo_size = 2;
         INSERT INTO uploads (id, user_id, session, target, channel_id, name, size, format,
                              width, height, thumbnail_size, expires_at)
         VALUES (3, 1, 1, 'channel', 1, 'a.png', 3, 'png', 8, 9, 2, 99),
                (4, 1, 2, 'channel', 1, 'b.txt', 5, NULL, NULL, NULL, NULL, 98),
                (5, 1, 1, 'avatar', NULL, 'c.png', 3, 'png', 8, 8, NULL, 97),
                (6, 1, 1, 'server_photo', NULL, 'd.webp', 3, 'webp', 8, 8, NULL, 96),
                (8, 1, 1, 'gif_library', NULL, 'e.gif', 3, 'gif', 8, 7, 2, 95);
         UPDATE uploads SET file_hash = '{a}', file_signature = 'png' WHERE id IN (3, 5);
         UPDATE uploads SET thumbnail_hash = '{b}' WHERE id = 3;",
        id = "1".repeat(32),
    );
    connection.execute_batch(&populate).unwrap();
    connection
}

fn migrated() -> Connection {
    let mut connection = populated_0024();
    migrate(&mut connection).unwrap();
    connection
}

fn refs(connection: &Connection, letter: char) -> i64 {
    let sql = "SELECT refs FROM blobs WHERE hash = ?1";
    let row = connection.query_row(sql, [hash(letter)], |row| row.get(0));
    row.unwrap()
}

#[test]
fn uploads_contents_and_references_go_through() {
    let mut connection = populated_0024();
    let before = uploads(&connection);
    assert_eq!(before.len(), 5);
    let counted = |connection: &Connection| ['a', 'b', 'c'].map(|letter| refs(connection, letter));
    assert_eq!(counted(&connection), [2, 2, 0]);
    migrate(&mut connection).unwrap();
    assert_eq!(uploads(&connection), before);
    assert_eq!(counted(&connection), [2, 2, 0]);
    // Started again: nothing left to do, nothing changed.
    migrate(&mut connection).unwrap();
    assert_eq!(uploads(&connection), before);
    let version = connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0));
    assert_eq!(version.unwrap(), latest_version());
    let broken = connection.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(broken.unwrap(), 0);
}

/// The rebuilt table keeps its triggers, its indexes, its links and its
/// refusals.
#[test]
fn the_rebuilt_uploads_behave_as_before() {
    let connection = migrated();
    connection
        .execute("DELETE FROM uploads WHERE id = 3", [])
        .unwrap();
    assert_eq!((refs(&connection, 'a'), refs(&connection, 'b')), (1, 1));
    let fill = "UPDATE uploads SET file_hash = ?1 WHERE id = 4";
    connection.execute(fill, [hash('c')]).unwrap();
    assert_eq!(refs(&connection, 'c'), 1);
    let indexes = "SELECT COUNT(*) FROM sqlite_schema
                   WHERE type = 'index' AND tbl_name = 'uploads' AND name LIKE 'uploads_by_%'";
    let count = connection.query_row(indexes, [], |row| row.get::<_, i64>(0));
    assert_eq!(count.unwrap(), 4);
    for refused in [
        "UPDATE uploads SET target = 'other' WHERE id = 4",
        "UPDATE uploads SET width = 9 WHERE id = 5",
        "UPDATE uploads SET thumbnail_size = 2 WHERE id = 6",
        "UPDATE uploads SET thumbnail_size = NULL WHERE id = 8",
        "UPDATE uploads SET channel_id = NULL WHERE id = 4",
        "UPDATE uploads SET user_id = 2 WHERE id = 4",
    ] {
        assert!(connection.execute(refused, []).is_err(), "{refused}");
    }
    // An identifier is never given twice.
    connection
        .execute("DELETE FROM uploads WHERE id = 8", [])
        .unwrap();
    insert_background(&connection, ("png", 8, 8), None, 3).unwrap();
    assert_eq!(connection.last_insert_rowid(), 9);
    connection.execute("DELETE FROM channels", []).unwrap();
    connection.execute("DELETE FROM users", []).unwrap();
    assert!(uploads(&connection).is_empty());
    assert_eq!(refs(&connection, 'a'), 0);
}

fn insert_background(
    connection: &Connection,
    (format, width, height): (&str, i64, i64),
    thumbnail: Option<i64>,
    size: i64,
) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO uploads (user_id, session, target, name, size, format, width, height,
                              thumbnail_size, expires_at)
         VALUES (1, 1, 'theme_background', 'a', ?1, ?2, ?3, ?4, ?5, 99)",
        params![size, format, width, height, thumbnail],
    )
}

#[test]
fn an_upload_may_target_the_background_of_the_theme() {
    let connection = migrated();
    let insert = |shape, thumbnail, size| insert_background(&connection, shape, thumbnail, size);
    assert!(insert(("jpeg", 2_560, 1_440), None, 1_048_576).is_ok());
    assert!(insert(("png", 1, 2_560), None, 1).is_ok());
    assert!(insert(("png", 8, 8), None, 1_048_577).is_err());
    assert!(insert(("webp", 8, 8), None, 3).is_err());
    assert!(insert(("png", 2_561, 1), None, 3).is_err());
    assert!(insert(("png", 1, 2_561), None, 3).is_err());
    assert!(insert(("png", 1_921, 1_920), None, 3).is_err());
    assert!(insert(("png", 8, 8), Some(2), 3).is_err());
}

/// Gives the server a theme with these columns, in row `row`.
fn set_theme(
    connection: &Connection,
    row: i64,
    values: &str,
    (letter, format): (Option<char>, Option<&str>),
    (size, width, height): (Option<i64>, Option<i64>, Option<i64>),
) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO server_theme (id, theme_id, theme_values, background, background_format,
                                   background_size, background_width, background_height)
         VALUES (?1, lower(hex(randomblob(16))), ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET background = excluded.background,
             background_format = excluded.background_format,
             background_size = excluded.background_size,
             background_width = excluded.background_width,
             background_height = excluded.background_height",
        params![row, values, letter.map(hash), format, size, width, height],
    )
}

const SMALL: (Option<i64>, Option<i64>, Option<i64>) = (Some(3), Some(8), Some(9));
const NONE: (Option<i64>, Option<i64>, Option<i64>) = (None, None, None);

#[test]
fn the_theme_references_its_background() {
    let connection = migrated();
    let counted = || (refs(&connection, 'a'), refs(&connection, 'c'));
    let set = |letter: Option<char>| match letter {
        Some(_) => set_theme(&connection, 1, "x", (letter, Some("png")), SMALL),
        None => set_theme(&connection, 1, "x", (None, None), NONE),
    };
    assert_eq!(counted(), (2, 0));
    set(Some('c')).unwrap();
    assert_eq!(counted(), (2, 1));
    set(Some('c')).unwrap();
    assert_eq!(counted(), (2, 1), "the same content is counted once");
    set(Some('a')).unwrap();
    assert_eq!(counted(), (3, 0));
    set(None).unwrap();
    assert_eq!(counted(), (2, 0));
    set(Some('c')).unwrap();
    let held = connection.execute("DELETE FROM blobs WHERE hash = ?1", [hash('c')]);
    assert!(held.is_err(), "a background in use cannot go");
    connection.execute("DELETE FROM server_theme", []).unwrap();
    assert_eq!(counted(), (2, 0));
}

#[test]
fn the_theme_is_single_and_whole() {
    let connection = migrated();
    let set = |values: &str, image, numbers| set_theme(&connection, 1, values, image, numbers);
    let png = (Some('a'), Some("png"));
    for (row, values, image, numbers) in [
        (2, "x", (None, None), NONE),
        (1, "", (None, None), NONE),
        (1, "x", (Some('a'), None), SMALL),
        (1, "x", (None, Some("png")), SMALL),
        (1, "x", png, (None, Some(8), Some(9))),
        (1, "x", png, (Some(3), None, Some(9))),
        (1, "x", png, (Some(3), Some(8), None)),
        (1, "x", (Some('a'), Some("webp")), SMALL),
        (1, "x", png, (Some(1_048_577), Some(8), Some(9))),
        (1, "x", png, (Some(3), Some(2_561), Some(1))),
        (1, "x", png, (Some(3), Some(1_921), Some(1_920))),
        // A content the database does not know.
        (1, "x", (Some('f'), Some("png")), SMALL),
    ] {
        let refused = set_theme(&connection, row, values, image, numbers);
        assert!(refused.is_err(), "{row} {values} {image:?} {numbers:?}");
    }
    // Bytes, not characters.
    assert!(set(&"é".repeat(8_193), (None, None), NONE).is_err());
    assert!(set(&"é".repeat(8_192), (None, None), NONE).is_ok());
}
