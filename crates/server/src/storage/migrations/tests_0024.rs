//! Migration 0024 on a database populated in version 23: the limits of the
//! videos take their default values, the bitrate of a share keeps its own,
//! every channel lets everyone send a webcam, and the columns hold the values
//! of the requirements only (F469, F470, F472, F473).

use disvoice_protocol::{Timestamp, VideoBitrate, VideoLimits};
use rusqlite::Connection;

use super::migrate_to;
use crate::server_info::SettingsStore;
use crate::storage::SqliteStore;

/// Database file in version 23: settings with a bitrate of their own, a
/// voice channel closed to the shares, a text channel.
fn populated_0023(path: &std::path::Path) -> Connection {
    let mut connection = Connection::open(path).unwrap();
    migrate_to(&mut connection, 23).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at, share_max_bitrate_kbps)
             VALUES (1, 'Serveur', 0, 6000);
             INSERT INTO channels (name, kind, bitrate_kbps, position, share)
             VALUES ('vocal', 'voice', 96, 0, 'nobody'), ('texte', 'text', NULL, 1, 'everyone');",
        )
        .unwrap();
    connection
}

#[test]
fn an_existing_database_reads_with_the_default_values() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = populated_0023(&path);
    // The settings of the channels are elsewhere from version 30 on.
    migrate_to(&mut connection, 24).unwrap();
    let rights: Vec<(String, String)> = connection
        .prepare("SELECT share, webcam FROM channels ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let everyone = || "everyone".to_owned();
    assert_eq!(
        rights,
        [("nobody".to_owned(), everyone()), (everyone(), everyone())]
    );
    drop(connection);
    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    let limits = VideoLimits {
        share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
        ..VideoLimits::default()
    };
    assert_eq!(store.server_settings().unwrap().video, limits);
}

#[test]
fn only_the_values_of_the_requirements_are_stored() {
    let mut connection = Connection::open_in_memory().unwrap();
    migrate_to(&mut connection, 24).unwrap();
    connection
        .execute_batch(
            "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
             INSERT INTO channels (name, kind, bitrate_kbps, position)
             VALUES ('vocal', 'voice', 64, 0);",
        )
        .unwrap();
    let set = |table: &str, column: &str, value: &str| {
        let update = format!("UPDATE {table} SET {column} = {value}");
        connection.execute(&update, []).is_ok()
    };
    let definitions = ["'480p'", "'720p'", "'1080p'", "'1440p'", "'p720'", "NULL"];
    let accepted = |column| definitions.map(|value| set("settings", column, value));
    assert_eq!(
        accepted("share_max_definition"),
        [false, true, true, true, false, false]
    );
    assert_eq!(
        accepted("webcam_max_definition"),
        [true, true, true, false, false, false]
    );
    for (column, inside, outside) in [
        (
            "share_max_frame_rate",
            &["30", "60"][..],
            &["15", "45", "61"][..],
        ),
        ("webcams_per_channel", &["1", "16"], &["0", "17", "2.5"]),
        (
            "webcam_max_bitrate_kbps",
            &["500", "6000"],
            &["499", "6001"],
        ),
    ] {
        for value in inside {
            assert!(set("settings", column, value), "{column} {value}");
        }
        for value in outside.iter().chain(&["NULL"]) {
            assert!(!set("settings", column, value), "{column} {value}");
        }
    }
    let rights = ["'everyone'", "'admins'", "'nobody'", "'members'", "NULL"];
    assert_eq!(
        rights.map(|right| set("channels", "webcam", right)),
        [true, true, true, false, false]
    );
}
