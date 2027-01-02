//! Migration 0028 on a database populated in version 27 (F586): the dates of
//! before are forgotten, the members are otherwise untouched.

use disvoice_protocol::{Nickname, PublicKey, Timestamp};
use rusqlite::Connection;

use super::migrate_to;
use crate::auth::login::{UserLookup, UserWriter};
use crate::storage::SqliteStore;

#[test]
fn members_already_there_have_no_date_and_new_ones_do() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    migrate_to(&mut connection, 27).unwrap();
    connection
        .execute_batch(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at,
                                history_floor, tagline)
             VALUES (7, zeroblob(32), 'Alice', 'alice', 100, 900, 3, 'Salut');
             INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO channels (id, name, kind, position) VALUES (4, 'un', 'text', 0);
             INSERT INTO admin_keys (public_key, added_at) VALUES (zeroblob(32), 0);",
        )
        .unwrap();
    drop(connection);

    let mut store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    let alice = store.user_by_key(&PublicKey::from_bytes([0; 32])).unwrap();
    let alice = alice.unwrap();
    assert_eq!((alice.id.get(), alice.nickname.as_str()), (7, "Alice"));
    let (key, nickname) = (
        PublicKey::from_bytes([1; 32]),
        Nickname::new("bob").unwrap(),
    );
    store.create_user(&key, &nickname, Timestamp(950)).unwrap();
    assert_eq!(store.last_seen_dates(), [None, Some(950)]);
    store.record_last_seen(alice.id, Timestamp(960)).unwrap();
    assert_eq!(store.last_seen_dates(), [Some(960), Some(950)]);
    drop(store);

    let connection = Connection::open(&path).unwrap();
    let kept: (i64, i64, String) = connection
        .query_row(
            // The floor is elsewhere from version 31 on.
            "SELECT u.created_at, a.floor_message_id, u.tagline FROM users u
             JOIN channel_access a ON a.user_id = u.id WHERE u.id = 7",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(kept, (100, 3, "Salut".to_owned()));
}
