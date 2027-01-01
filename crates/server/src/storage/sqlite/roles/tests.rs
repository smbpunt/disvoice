//! The roles as SQLite keeps them, and what it refuses.

use disvoice_protocol::{Nickname, RoleColor, ServerRight};

use super::*;
use crate::auth::login::UserWriter;
use crate::channel_settings::fixtures::every_own;
use crate::layout::ChannelWriter;
use crate::provisioning::Atomic;
use crate::rights::fixtures::{ADMIN, EVERYONE, MEMBER, id};
use crate::server_info::LayoutStore;

fn key(n: u8) -> PublicKey {
    PublicKey::from_bytes([n; 32])
}

fn create(store: &mut SqliteStore, n: u8) -> UserId {
    let nickname = Nickname::new(format!("user{n}")).unwrap();
    let created = store.create_user(&key(n), &nickname, Timestamp(0));
    created.unwrap().id
}

fn new_role(name: &str) -> NewRole {
    NewRole {
        name: RoleName::new(name).unwrap(),
        color: RoleColor::Turquoise,
        parent: id(EVERYONE),
    }
}

/// Name, color, parent, rights and order come back as they were written.
#[test]
fn a_saved_list_is_read_back() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let created = store.insert_role(&new_role("Équipe")).unwrap();
    let mut list = store.roles_now().unwrap().list().to_vec();
    let last = list.pop().unwrap();
    assert_eq!((last.id, last.rights), (created, OwnRights::default()));
    let changed = Role {
        name: RoleName::new("L'équipe").unwrap(),
        color: RoleColor::Pink,
        parent: Some(id(MEMBER)),
        rights: OwnRights::of(&ServerRight::ALL),
        ..last
    };
    list.insert(1, changed);
    store.save_roles(&list).unwrap();
    assert_eq!(store.roles_now().unwrap().list(), list);
}

/// Twice the same role is once, and a role that is gone leaves its holders
/// with nothing of it.
#[test]
fn a_holder_loses_a_deleted_role() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let alice = create(&mut store, 1);
    let role = store.insert_role(&new_role("Équipe")).unwrap();
    for day in [1, 2] {
        store.add_holder(&key(1), role, Timestamp(day)).unwrap();
    }
    assert!(store.roles_now().unwrap().holds(alice, role));
    store.delete_role(role).unwrap();
    let roles = store.roles_now().unwrap();
    assert!(!roles.holds(alice, role) && roles.is_visitor(alice));
}

/// A second built-in role of a kind, a name taken and an unknown parent are
/// refused by the database too.
#[test]
fn the_database_refuses_what_no_rule_lets_pass() {
    let store = SqliteStore::open_in_memory().unwrap();
    for values in [
        "'Chefs', 'chefs', 'admin', 'blue', NULL, 9",
        "'MEMBRE', 'membre', 'custom', 'blue', 3, 9",
        "'Seul', 'seul', 'custom', 'blue', NULL, 9",
        "'Seul', 'seul', 'custom', 'blue', 99, 9",
        "'Seul', 'seul', 'custom', 'red', 3, 9",
    ] {
        let sql = format!(
            "INSERT INTO roles (name, name_key, kind, color, parent_id, position) VALUES ({values})"
        );
        assert!(store.connection.execute(&sql, []).is_err(), "{values}");
    }
}

/// The roles kept in memory are those of the database after a change that
/// failed too.
#[test]
fn a_change_that_fails_leaves_the_roles_of_before() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let alice = create(&mut store, 1);
    let before = store.roles_now().unwrap();
    let failed = store.atomically(|store| {
        store.add_holder(&key(1), id(ADMIN), Timestamp(1))?;
        store.insert_role(&new_role("Équipe"))?;
        assert!(store.roles_now()?.powers_of(alice).unwrap().is_admin());
        Err::<(), _>(StoreError::Unavailable)
    });
    assert!(failed.is_err());
    assert_eq!(store.roles_now().unwrap(), before);
}

/// A server as large as it gets: 50 roles, each under the one before, 200
/// channels with all their settings of their own, 1,000 identities with three
/// roles each.
fn large() -> SqliteStore {
    let mut store = SqliteStore::open_in_memory().unwrap();
    crate::storage::publication::tests::initialize(&mut store);
    let mut parent = id(EVERYONE);
    let mut created = Vec::new();
    for n in store.roles_now().unwrap().list().len()..disvoice_protocol::MAX_ROLES {
        let role = NewRole {
            parent,
            ..new_role(&format!("role {n}"))
        };
        parent = store.insert_role(&role).unwrap();
        created.push(parent);
    }
    let mut list = store.roles_now().unwrap().list().to_vec();
    for (role, right) in list.iter_mut().zip(ServerRight::ALL.iter().cycle()) {
        role.rights = OwnRights::of(&[*right]);
    }
    store.save_roles(&list).unwrap();
    for n in 0..200 {
        let name = disvoice_protocol::ChannelName::new(format!("c{n}")).unwrap();
        let create = crate::layout::LayoutEdit::CreateChannel {
            category_id: None,
            name,
            channel_type: disvoice_protocol::ChannelType::Text,
        };
        crate::layout::write(&mut store, create);
    }
    // Ten lists of its own for each, of three roles.
    let mut channels = store.layout().unwrap().channels;
    for (n, channel) in channels.iter_mut().enumerate() {
        let roles = created.iter().cycle().skip(n).take(3);
        let roles: Vec<u64> = roles.map(|role| role.get()).collect();
        channel.own = every_own(&roles);
    }
    store.save_channels(&channels).unwrap();
    for n in 0..1_000_usize {
        let mut bytes = [0; 32];
        bytes[..8].copy_from_slice(&n.to_be_bytes());
        let key = PublicKey::from_bytes(bytes);
        let nickname = Nickname::new(format!("user{n}")).unwrap();
        store.create_user(&key, &nickname, Timestamp(0)).unwrap();
        for role in created.iter().cycle().skip(n).take(3) {
            store.add_holder(&key, *role, Timestamp(0)).unwrap();
        }
    }
    store
}

/// The rights of everyone are read again from the database in less than 10 ms,
/// on a server as large as it gets. A measure, run by hand, in release:
/// `cargo test --release -p disvoice-server --lib rights_are_rebuilt -- --ignored --nocapture`.
#[test]
#[ignore = "measure"]
fn the_rights_are_rebuilt_in_time() {
    let mut store = large();
    let mut times: Vec<_> = (0..50)
        .map(|_| {
            // It reads the roles and compares who sees what (F608).
            let start = std::time::Instant::now();
            store.touch_roles().unwrap();
            let stored = store.stored_rights().unwrap();
            let time = start.elapsed();
            assert_eq!(stored.roles.list().len(), disvoice_protocol::MAX_ROLES);
            assert!(stored.channels.layout().channels.len() >= 200);
            time
        })
        .collect();
    times.sort();
    let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
    eprintln!("rights rebuilt in {median:?}, {worst:?} at worst");
    assert!(median < std::time::Duration::from_millis(10));
}
