//! First start: database initialized and file applied together, or
//! nothing at all.

use disvoice_protocol::{CategoryId, CategoryName, ServerName, Timestamp};

use super::*;
use crate::config::Change;
use crate::provisioning::seed_and_apply;
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

fn settings() -> InitialSettings {
    InitialSettings {
        name: ServerName::new("Neuf").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([2; 16]),
        now: Timestamp(0),
    }
}

fn stamp() -> Stamp {
    Stamp {
        now: Timestamp(0),
        author: None,
    }
}

/// An inapplicable change (unknown category): the database stays empty,
/// the next start will start over from the file.
fn failure_leaves_the_base_empty<S: Store>(mut store: S) {
    let changes = [
        Change::AddAdmin(admin()),
        Change::RenameCategory {
            id: CategoryId::new(9).unwrap(),
            from: CategoryName::new("a").unwrap(),
            to: CategoryName::new("b").unwrap(),
        },
    ];
    let result = seed_and_apply(&mut store, &settings(), &network(), &changes, stamp());
    assert!(result.is_err());
    assert!(!store.is_initialized().unwrap());
}

/// Without failure, the database is initialized and the file applied; a
/// second time, the already initialized database is refused, without writing anything.
fn success_seeds_and_applies<S: Store>(mut store: S) {
    let changes = [Change::AddAdmin(admin())];
    seed_and_apply(&mut store, &settings(), &network(), &changes, stamp()).unwrap();
    assert!(store.is_initialized().unwrap());
    assert_eq!(store.admin_keys().unwrap(), [admin()]);
    let again = [Change::AddAdmin(other())];
    let result = seed_and_apply(&mut store, &settings(), &network(), &again, stamp());
    assert!(result.is_err());
    assert_eq!(store.admin_keys().unwrap(), [admin()]);
}

#[test]
fn seeding_is_all_or_nothing_in_memory() {
    failure_leaves_the_base_empty(MemoryStore::default());
    success_seeds_and_applies(MemoryStore::default());
}

#[test]
fn seeding_is_all_or_nothing_in_sqlite() {
    failure_leaves_the_base_empty(SqliteStore::open_in_memory().unwrap());
    success_seeds_and_applies(SqliteStore::open_in_memory().unwrap());
}
