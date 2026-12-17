//! Migration 0012 on a database populated in version 11: the threshold of
//! the storage alert is 80 %, and stays between 1 and 100 %.

use rusqlite::Connection;

use super::{migrate, migrate_to};

#[test]
fn the_alert_threshold_is_80_percent_and_bounded() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 11).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0)",
            [],
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    let threshold: i64 = connection
        .query_row("SELECT storage_alert_percent FROM settings", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(threshold, 80);
    let set = |percent: i64| {
        connection.execute("UPDATE settings SET storage_alert_percent = ?1", [percent])
    };
    assert!(set(0).is_err());
    assert!(set(1).is_ok());
    assert!(set(100).is_ok());
    assert!(set(101).is_err());
}
