//! Migration 0023 on a database populated in version 22: the attenuation is
//! 70 %, and the column holds the eleven values only (F437).

use rusqlite::Connection;

use super::{migrate, migrate_to};

/// Database in version 22 with its settings; then migrated.
fn populated_0022() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 22).unwrap();
    connection
        .execute(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0)",
            [],
        )
        .unwrap();
    migrate(&mut connection).unwrap();
    connection
}

fn set(connection: &Connection, value: &str) -> bool {
    connection
        .execute(
            &format!("UPDATE settings SET priority_attenuation_percent = {value}"),
            [],
        )
        .is_ok()
}

#[test]
fn the_attenuation_is_70_percent() {
    let connection = populated_0022();
    let percent: i64 = connection
        .query_row(
            "SELECT priority_attenuation_percent FROM settings",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(percent, 70);
}

#[test]
fn only_the_eleven_values_are_stored() {
    let connection = populated_0022();
    let accepted: Vec<i64> = (-20..=120)
        .filter(|percent| set(&connection, &percent.to_string()))
        .collect();
    assert_eq!(accepted, [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    for refused in ["NULL", "10.5", "'high'"] {
        assert!(!set(&connection, refused), "{refused}");
    }
}
