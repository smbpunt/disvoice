//! Migration 0031 on a database populated in version 30 (F54, X193): everyone
//! keeps their old date in the channels that they see, nobody has any in the
//! others, and no message is lost.

use disvoice_protocol::{ChannelId, Timestamp, UserId};
use rusqlite::Connection;

use super::migrate_to;
use crate::chat::ChannelLookup;
use crate::rights::HistoryFloor;
use crate::storage::SqliteStore;

/// Alice is an admin, Bob a member, Carol a visitor, Dave is banned and Eve was
/// until yesterday; a channel where the members go, one for everybody, one for
/// the admins, and a conversation.
const FILLED: &str = "
    INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
    INSERT INTO users (id, public_key, nickname, nickname_key, created_at, history_floor) VALUES
        (1, CAST(x'01' || zeroblob(31) AS BLOB), 'Alice', 'alice', 0, 0),
        (2, CAST(x'02' || zeroblob(31) AS BLOB), 'Bob', 'bob', 0, 2),
        (3, CAST(x'03' || zeroblob(31) AS BLOB), 'Carol', 'carol', 0, 3),
        (4, CAST(x'04' || zeroblob(31) AS BLOB), 'Dave', 'dave', 0, 1),
        (5, CAST(x'05' || zeroblob(31) AS BLOB), 'Eve', 'eve', 0, 1);
    INSERT INTO role_holders (public_key, role_id, given_at) VALUES
        (CAST(x'01' || zeroblob(31) AS BLOB), 1, 0),
        (CAST(x'02' || zeroblob(31) AS BLOB), 4, 0);
    INSERT INTO bans (public_key, created_at, expires_at) VALUES
        (CAST(x'04' || zeroblob(31) AS BLOB), 0, NULL),
        (CAST(x'05' || zeroblob(31) AS BLOB), 0, 1000);
    INSERT INTO channels (id, name, kind, position) VALUES
        (1, 'membres', 'text', 0), (2, 'accueil', 'text', 1), (3, 'admins', 'text', 2);
    INSERT INTO channels (id, name, kind, position, place) VALUES
        (4, '', 'text', 0, 'direct');
    INSERT INTO permission_lists (id, channel_id, action) VALUES
        (100, 2, 'view'), (101, 3, 'view');
    INSERT INTO permission_list_roles (list_id, role_id) VALUES (100, 3);
    INSERT INTO messages (id, channel_id, author_id, body, created_at) VALUES
        (1, 1, 1, 'un', 0), (2, 2, 2, 'deux', 0), (3, 3, 1, 'trois', 0), (4, 4, 1, 'quatre', 0);";

fn messages(connection: &Connection) -> Vec<String> {
    let mut statement = connection
        .prepare("SELECT id || ' ' || channel_id || ' ' || body FROM messages ORDER BY id")
        .unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn everyone_keeps_their_date_where_they_see() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    migrate_to(&mut connection, 30).unwrap();
    connection.execute_batch(FILLED).unwrap();
    let before = messages(&connection);
    assert_eq!(before.len(), 4);
    drop(connection);

    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    for (user, expected) in [
        (1, [Some(0), Some(0), Some(0), None]),
        (2, [Some(2), Some(2), None, None]),
        (3, [None, Some(3), None, None]),
        // Banned: nothing. A ban that is over took nothing away.
        (4, [None, None, None, None]),
        (5, [None, Some(1), None, None]),
    ] {
        let since = [1, 2, 3, 4].map(|channel| {
            let channel = ChannelId::new(channel).unwrap();
            let user = UserId::new(user).unwrap();
            let since = store.read_since(channel, user).unwrap();
            since.map(HistoryFloor::get)
        });
        assert_eq!(since, expected, "{user}");
    }
    drop(store);

    let connection = Connection::open(&path).unwrap();
    assert_eq!(messages(&connection), before);
    assert!(
        connection
            .prepare("SELECT history_floor FROM users")
            .is_err()
    );
    let broken: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(broken, 0);
}
