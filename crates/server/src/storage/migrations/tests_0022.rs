//! Migration 0022 on a database populated in version 21: the previews are
//! enabled, both lists empty, and a domain is stored lowercase, without a
//! final dot, once per list, in its place.

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Database in version 21 with its settings; then migrated.
fn populated_0021() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 21).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0)",
            [],
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    connection
}

fn insert(connection: &Connection, list: &str, position: i64, domain: &str) -> bool {
    connection
        .execute(
            "INSERT INTO link_preview_domains (list, position, domain) VALUES (?1, ?2, ?3)",
            rusqlite::params![list, position, domain],
        )
        .is_ok()
}

#[test]
fn the_previews_are_enabled_with_empty_lists() {
    let connection = populated_0021();
    let state: String = connection
        .query_row("SELECT link_previews FROM settings", [], |row| row.get(0))
        .unwrap();
    assert_eq!(state, "enabled");
    let domains: i64 = connection
        .query_row("SELECT COUNT(*) FROM link_preview_domains", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(domains, 0);
    let refused = connection.execute("UPDATE settings SET link_previews = 'off'", []);
    assert!(refused.is_err());
    let disabled = connection.execute("UPDATE settings SET link_previews = 'disabled'", []);
    assert!(disabled.is_ok());
}

#[test]
fn a_domain_is_stored_once_per_list_in_its_shape() {
    let connection = populated_0021();
    assert!(insert(&connection, "allowed", 0, "example.com"));
    assert!(insert(&connection, "blocked", 0, "example.com"));
    assert!(!insert(&connection, "allowed", 1, "example.com"));
    assert!(!insert(&connection, "allowed", 0, "other.example"));
    assert!(!insert(&connection, "other", 1, "a.example"));
    assert!(!insert(&connection, "allowed", 1, "Example.org"));
    assert!(!insert(&connection, "allowed", 1, "evil.example."));
    assert!(!insert(&connection, "allowed", 1, "localhost"));
    assert!(!insert(&connection, "allowed", 100, "a.example"));
    assert!(insert(&connection, "allowed", 99, "a.example"));
}
