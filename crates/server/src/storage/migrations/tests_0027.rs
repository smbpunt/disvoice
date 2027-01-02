//! Migration 0027 on a database populated in version 26: the notes of the chat
//! are kept, those of an entry that played now say `launched`; and the note of
//! a playlist finds its place (F539, F563).

use disvoice_protocol::{
    EntryNote, MAX_PREVIEW_TITLE_CHARS, MessageContent, MessageId, PlaybackMedia, PlaybackNote,
    PlaybackOutcome, PreviewTitle, Timestamp, VideoId,
};
use rusqlite::Connection;
use rusqlite::types::Value;

use super::migrate_to;
use crate::chat::MessageReader;
use crate::storage::SqliteStore;

const VIDEO: &str = "dQw4w9Wg-_Q";

/// A server with a member, a text channel, four messages that carry a note,
/// and one that is only text.
const SERVER: &str = "INSERT INTO settings (id, name, created_at, max_users)
     VALUES (1, 'Serveur', 0, 12);
     INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
     VALUES (1, zeroblob(32), 'alice', 'alice', 0, 0);
     INSERT INTO channels (id, name, kind, position) VALUES (1, 'texte', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, body, created_at)
     VALUES (1, 1, 1, '', 10), (2, 1, 1, '', 20), (3, 1, 1, '', 30), (4, 1, 1, '', 40),
            (5, 1, 1, 'du texte', 50);";

fn version_26() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    prepare(&mut connection);
    connection
}

fn prepare(connection: &mut Connection) {
    connection
        .pragma_update(None, "foreign_keys", true)
        .unwrap();
    migrate_to(connection, 26).unwrap();
    connection.execute_batch(SERVER).unwrap();
}

/// F539: every note is still there, under its message, and reads back.
#[test]
fn the_notes_already_left_are_kept() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("base.sqlite");
    let mut connection = Connection::open(&path).unwrap();
    prepare(&mut connection);
    connection
        .execute_batch(&format!(
            "INSERT INTO playback_notes (message_id, media, video_id, title, outcome)
             VALUES (1, 'music', '{VIDEO}', 'Un', 'played'),
                    (2, 'video', '{VIDEO}', 'Deux', 'blocked'),
                    (3, 'video', '{VIDEO}', 'Trois', 'live'),
                    (4, 'music', '{VIDEO}', 'Quatre', 'failed');"
        ))
        .unwrap();
    drop(connection);

    let store = SqliteStore::open(&path, Timestamp(0)).unwrap();
    for (id, media, title, outcome) in [
        (1, PlaybackMedia::Music, "Un", PlaybackOutcome::Launched),
        (2, PlaybackMedia::Video, "Deux", PlaybackOutcome::Blocked),
        (3, PlaybackMedia::Video, "Trois", PlaybackOutcome::Live),
        (4, PlaybackMedia::Music, "Quatre", PlaybackOutcome::Failed),
    ] {
        let note = PlaybackNote::Entry(EntryNote {
            media,
            video_id: VideoId::new(VIDEO).unwrap(),
            title: PreviewTitle::new(title).unwrap(),
            outcome,
        });
        let message = store.message(MessageId::new(id).unwrap()).unwrap().unwrap();
        assert_eq!(message.content, MessageContent::Playback(note));
    }
    let text = store.message(MessageId::new(5).unwrap()).unwrap().unwrap();
    assert!(text.content.as_text().is_some());
}

fn migrated() -> Connection {
    let mut connection = version_26();
    super::migrate(&mut connection).unwrap();
    connection
}

/// A note: media, video, outcome, playlist, added and title.
type Row = [Value; 6];

fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn entry() -> Row {
    let (media, video) = (text("music"), text(VIDEO));
    let outcome = text("launched");
    [media, video, outcome, Value::Null, Value::Null, text("T")]
}

fn playlist() -> Row {
    let (media, playlist) = (text("video"), text("PL-1_a"));
    let added = Value::Integer(100);
    [media, Value::Null, Value::Null, playlist, added, text("T")]
}

/// Writes this note under message 1, then removes it.
fn takes(connection: &Connection, row: &Row) -> bool {
    let written = connection.execute(
        "INSERT INTO playback_notes (message_id, media, video_id, outcome, playlist_id, added,
                                     title)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
        row.clone(),
    );
    connection
        .execute("DELETE FROM playback_notes", [])
        .unwrap();
    written.is_ok()
}

/// F563: a note is that of an entry or that of a playlist, never half of each.
#[test]
fn a_note_is_that_of_an_entry_or_of_a_playlist() {
    let connection = migrated();
    let longest = text(&"é".repeat(MAX_PREVIEW_TITLE_CHARS));
    let too_long = text(&"é".repeat(MAX_PREVIEW_TITLE_CHARS + 1));
    let int = Value::Integer;
    for (row, column, value, accepted) in [
        (entry(), 2, text("launched"), true),
        (entry(), 2, text("live"), true),
        (entry(), 2, text("played"), false),
        (entry(), 2, Value::Null, false),
        (entry(), 1, text("dQw4w9Wg-_é"), false),
        (entry(), 1, Value::Null, false),
        (entry(), 3, text("PL-1_a"), false),
        (entry(), 4, int(1), false),
        (entry(), 5, Value::Null, false),
        (entry(), 0, Value::Null, false),
        (playlist(), 0, text("music"), true),
        (playlist(), 0, text("film"), false),
        (playlist(), 5, longest, true),
        (playlist(), 5, Value::Null, true),
        (playlist(), 5, too_long, false),
        (playlist(), 5, text(""), false),
        (playlist(), 4, int(1), true),
        (playlist(), 4, int(200), true),
        (playlist(), 4, int(0), false),
        (playlist(), 4, int(201), false),
        (playlist(), 4, Value::Null, false),
        (playlist(), 3, text(&"a".repeat(64)), true),
        (playlist(), 3, text(&"a".repeat(65)), false),
        (playlist(), 3, text("PL/1"), false),
        (playlist(), 3, Value::Null, false),
        (playlist(), 2, text("launched"), false),
        (playlist(), 1, text(VIDEO), false),
    ] {
        let mut row = row;
        row[column] = value;
        assert_eq!(takes(&connection, &row), accepted, "{row:?}");
    }
}

/// F540: as before, the note leaves with its message.
#[test]
fn a_note_still_leaves_with_its_message() {
    let connection = migrated();
    connection
        .execute_batch(
            "INSERT INTO playback_notes (message_id, media, playlist_id, added)
             VALUES (1, 'music', 'PLa', 2), (2, 'music', 'PLa', 2);
             DELETE FROM messages WHERE id = 1;",
        )
        .unwrap();
    let left = "SELECT message_id FROM playback_notes";
    let left: i64 = connection.query_row(left, [], |row| row.get(0)).unwrap();
    assert_eq!(left, 2);
    let orphan = "INSERT INTO playback_notes (message_id, media, playlist_id, added)
                  VALUES (9, 'music', 'PLa', 2)";
    assert!(connection.execute(orphan, []).is_err());
}
