//! Migration 0026 on a database populated in version 25: music and videos are
//! on, without a music program, everyone can launch in every voice channel;
//! the notes of the chat hold the values of the protocol only, and leave with
//! their message (F540, F541, F542, F545).

use disvoice_protocol::{MAX_PREVIEW_TITLE_CHARS, Timestamp};
use rusqlite::Connection;

use super::migrate_to;
use crate::playback::settings::PlaybackSettings;
use crate::server_info::SettingsStore;
use crate::storage::SqliteStore;

/// A server with a member, a voice channel closed to the webcams, a text
/// channel and a message in each.
const SERVER: &str = "INSERT INTO settings (id, name, created_at, max_users)
     VALUES (1, 'Serveur', 0, 12);
     INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
     VALUES (1, zeroblob(32), 'alice', 'alice', 0, 0);
     INSERT INTO channels (id, name, kind, bitrate_kbps, position, webcam)
     VALUES (1, 'vocal', 'voice', 96, 0, 'nobody'), (2, 'texte', 'text', NULL, 1, 'everyone');
     INSERT INTO messages (id, channel_id, author_id, body, created_at)
     VALUES (1, 1, 1, 'un', 10), (2, 2, 1, '', 20);";

/// The schema of this version, before the notes of the next one.
fn version_26() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(&mut connection, 26).unwrap();
    connection.execute_batch(SERVER).unwrap();
    connection
}

#[test]
fn an_existing_database_reads_with_the_default_values() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    migrate_to(&mut connection, 25).unwrap();
    connection.execute_batch(SERVER).unwrap();
    // The settings of the channels are elsewhere from version 30 on.
    migrate_to(&mut connection, 26).unwrap();
    let launch: Vec<(String, String)> = connection
        .prepare("SELECT webcam, playback FROM channels ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let everyone = || "everyone".to_owned();
    assert_eq!(
        launch,
        [("nobody".to_owned(), everyone()), (everyone(), everyone())]
    );
    drop(connection);

    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    let settings = store.server_settings().unwrap();
    assert_eq!(settings.playback, PlaybackSettings::default());
    assert_eq!(settings.max_users.get(), 12);
}

#[test]
fn only_the_values_of_the_requirements_are_stored() {
    let connection = version_26();
    let set = |table: &str, column: &str, value: &str| {
        let update = format!("UPDATE {table} SET {column} = {value}");
        connection.execute(&update, []).is_ok()
    };
    let rights = ["'everyone'", "'admins'", "'nobody'", "'members'", "NULL"];
    assert_eq!(
        rights.map(|right| set("channels", "playback", right)),
        [true, true, true, false, false]
    );
    let states = ["'enabled'", "'disabled'", "'on'", "1", "NULL"];
    assert_eq!(
        states.map(|state| set("settings", "playback_enabled", state)),
        [true, true, false, false, false]
    );
    let keys = [
        "NULL",
        "randomblob(32)",
        "zeroblob(31)",
        "zeroblob(33)",
        "'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'",
    ];
    assert_eq!(
        keys.map(|key| set("settings", "companion_key", key)),
        [true, true, false, false, false]
    );
}

/// Writes this note under message 2, then removes it.
fn takes_note(connection: &Connection, [media, video, title, outcome]: [&str; 4]) -> bool {
    let written = connection.execute(
        "INSERT INTO playback_notes (message_id, media, video_id, title, outcome)
         VALUES (2, ?1, ?2, ?3, ?4)",
        [media, video, title, outcome],
    );
    connection
        .execute("DELETE FROM playback_notes", [])
        .unwrap();
    written.is_ok()
}

#[test]
fn a_note_holds_the_values_of_the_protocol_only() {
    let connection = version_26();
    let longest = "é".repeat(MAX_PREVIEW_TITLE_CHARS);
    let too_long = "é".repeat(MAX_PREVIEW_TITLE_CHARS + 1);
    let id = "dQw4w9Wg-_Q";
    for note in [
        ["music", id, "Un titre", "played"],
        ["video", id, &longest, "blocked"],
        ["video", id, "T", "live"],
        ["music", id, "T", "failed"],
    ] {
        assert!(takes_note(&connection, note), "{note:?}");
    }
    for note in [
        ["film", id, "T", "played"],
        ["video", id, "T", "stopped"],
        ["video", id, "", "played"],
        ["video", id, &too_long, "played"],
        ["video", "dQw4w9Wg-_", "T", "played"],
        ["video", "dQw4w9Wg-_QQ", "T", "played"],
        ["video", "dQw4w9Wg/_Q", "T", "played"],
        ["video", "dQw4w9Wg-_é", "T", "played"],
    ] {
        assert!(!takes_note(&connection, note), "{note:?}");
    }
}

/// F540: whatever deletes the message, its note leaves too; a note needs a
/// message, and a message has one note at most.
#[test]
fn a_note_leaves_with_its_message() {
    let connection = version_26();
    let note = |message: u32| {
        let insert = format!(
            "INSERT INTO playback_notes (message_id, media, video_id, title, outcome)
             VALUES ({message}, 'video', 'dQw4w9WgXcQ', 'T', 'played')"
        );
        connection.execute(&insert, []).is_ok()
    };
    assert!(note(1) && note(2));
    assert!(!note(2), "one note per message");
    assert!(!note(9), "no message 9");
    let left = || -> Vec<i64> {
        connection
            .prepare("SELECT message_id FROM playback_notes")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    connection
        .execute("DELETE FROM messages WHERE id = 1", [])
        .unwrap();
    assert_eq!(left(), [2]);
    connection
        .execute("DELETE FROM channels WHERE id = 2", [])
        .unwrap();
    assert!(left().is_empty());
}
