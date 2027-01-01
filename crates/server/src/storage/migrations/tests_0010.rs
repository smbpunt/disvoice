//! Migration 0010 on a database populated in version 9: channels keep their
//! files and messages forever, the server has a maximum file size of 10 MiB
//! and no quota.

use rusqlite::Connection;

use super::migrate_to;

/// Database in version 9: one channel, settings.
fn populated_0009() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 9).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO channels (id, name, kind, bitrate_kbps, position)
             VALUES (1, 'général', 'text', NULL, 0);",
        )
        .unwrap();
    // The settings of the channels leave their columns with 0030.
    migrate_to(&mut connection, 29).unwrap();
    connection
}

#[test]
fn existing_channels_keep_everything_forever() {
    let connection = populated_0009();
    let kept: (String, String) = connection
        .query_row(
            "SELECT keep_files, keep_messages FROM channels",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(kept, ("forever".to_owned(), "forever".to_owned()));
    let refused = connection.execute("UPDATE channels SET keep_files = 'days_8'", []);
    assert!(refused.is_err());
    assert!(
        connection
            .execute("UPDATE channels SET keep_messages = 'days_365'", [])
            .is_ok()
    );
}

#[test]
fn the_server_gets_10_mib_files_and_no_quota() {
    let connection = populated_0009();
    let limits: (i64, Option<i64>, Option<i64>) = connection
        .query_row(
            "SELECT max_file_bytes, total_quota_bytes, member_quota_bytes FROM settings",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(limits, (10_485_760, None, None));
    for refused in [
        "UPDATE settings SET max_file_bytes = 1048575",
        "UPDATE settings SET max_file_bytes = 1073741825",
        "UPDATE settings SET total_quota_bytes = 0",
        "UPDATE settings SET member_quota_bytes = 0",
    ] {
        assert!(connection.execute(refused, []).is_err(), "{refused}");
    }
}
