//! Migration 0029 on a database populated in version 28 (F592, X193): the
//! admins stay admins, those who never connected included, the others become
//! visitors, and nothing else moves.

use disvoice_protocol::{PublicKey, RoleKind, ServerRight, Timestamp, UserId};
use rusqlite::Connection;

use super::migrate_to;
use crate::moderation::AdminKeys;
use crate::rights::fixtures;
use crate::roles::RolesReader;
use crate::storage::SqliteStore;

const FILLED: &str = "
    INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
    INSERT INTO users (id, public_key, nickname, nickname_key, created_at) VALUES
        (7, zeroblob(32), 'Alice', 'alice', 100),
        (8, CAST(x'01' || zeroblob(31) AS BLOB), 'Bob', 'bob', 200);
    INSERT INTO channels (id, name, kind, position) VALUES (3, 'général', 'text', 0);
    INSERT INTO messages (id, channel_id, author_id, body, created_at)
        VALUES (5, 3, 8, 'bonjour', 300);
    INSERT INTO admin_keys (public_key, added_at) VALUES
        (zeroblob(32), 10), (CAST(x'02' || zeroblob(31) AS BLOB), 20);";

fn key(first: u8) -> PublicKey {
    let mut bytes = [0; 32];
    bytes[0] = first;
    PublicKey::from_bytes(bytes)
}

fn messages(connection: &Connection) -> Vec<(i64, i64, String)> {
    let mut statement = connection
        .prepare("SELECT id, channel_id, body FROM messages")
        .unwrap();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
    rows.unwrap().map(Result::unwrap).collect()
}

#[test]
fn the_admins_stay_and_the_others_become_visitors() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    migrate_to(&mut connection, 28).unwrap();
    connection.execute_batch(FILLED).unwrap();
    let before = messages(&connection);
    assert_eq!(before.len(), 1);
    drop(connection);

    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    let roles = store.roles_now().unwrap();
    let [alice, bob] = [7, 8].map(|id| UserId::new(id).unwrap());
    assert!(roles.powers_of(alice).unwrap().is_admin());
    assert!(roles.is_visitor(bob));
    // The second one never connected.
    assert_eq!(store.admin_keys().unwrap(), [key(0), key(2)]);
    drop(store);

    let connection = Connection::open(&path).unwrap();
    assert_eq!(messages(&connection), before);
    let dates: Vec<i64> = connection
        .prepare("SELECT given_at FROM role_holders ORDER BY given_at")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(dates, [10, 20]);
    assert!(connection.prepare("SELECT * FROM admin_keys").is_err());
}

/// The roles that every server starts with are those of the tests, in the
/// same order; only "Membre" gives a right.
#[test]
fn a_new_server_has_the_initial_roles() {
    let store = SqliteStore::open_in_memory().unwrap();
    let roles = store.roles_now().unwrap();
    let shown = |list: &[crate::rights::Role]| -> Vec<_> {
        let shown = list.iter().map(|role| {
            let rights: Vec<ServerRight> = role.rights.iter().collect();
            (role.id, role.name.clone(), role.kind, role.parent, rights)
        });
        shown.collect()
    };
    assert_eq!(shown(roles.list()), shown(&fixtures::initial()));
    let kinds: Vec<RoleKind> = roles.list().iter().map(|role| role.kind).collect();
    let (admin, everyone) = (RoleKind::Admin, RoleKind::Everyone);
    assert_eq!(
        kinds,
        [admin, RoleKind::Custom, RoleKind::Visitor, everyone]
    );
}
