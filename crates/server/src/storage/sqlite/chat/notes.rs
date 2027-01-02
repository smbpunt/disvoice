//! Notes of the music and videos (`playback_notes`, F539): written with their
//! message, whose text stays empty.

use disvoice_protocol::{
    EntryNote, MessageId, PlaybackMedia, PlaybackNote, PlaybackOutcome, PlaylistNote, PreviewTitle,
};
use rusqlite::{Connection, params};

use crate::playback::notes::{NoteDraft, NoteWriter};
use crate::storage::StoreError;
use crate::storage::sqlite::{SqliteStore, id_from_sql, id_to_sql, search};

/// Media as written in the column `media`, the value of the protocol.
fn media_to_sql(media: PlaybackMedia) -> &'static str {
    match media {
        PlaybackMedia::Music => "music",
        PlaybackMedia::Video => "video",
    }
}

/// Outcome as written in the column `outcome`, the value of the protocol.
fn outcome_to_sql(outcome: PlaybackOutcome) -> &'static str {
    match outcome {
        PlaybackOutcome::Launched => "launched",
        PlaybackOutcome::Blocked => "blocked",
        PlaybackOutcome::Live => "live",
        PlaybackOutcome::Failed | PlaybackOutcome::Unknown => "failed",
    }
}

/// Writes the note of the message `id`.
fn insert(connection: &Connection, id: i64, note: &PlaybackNote) -> rusqlite::Result<usize> {
    match note {
        PlaybackNote::Entry(EntryNote {
            media,
            video_id,
            title,
            outcome,
        }) => connection.execute(
            "INSERT INTO playback_notes (message_id, media, video_id, title, outcome)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                media_to_sql(*media),
                video_id.as_str(),
                title.as_str(),
                outcome_to_sql(*outcome)
            ],
        ),
        PlaybackNote::Playlist(PlaylistNote {
            media,
            playlist_id,
            title,
            added,
        }) => connection.execute(
            "INSERT INTO playback_notes (message_id, media, playlist_id, title, added)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                media_to_sql(*media),
                playlist_id.as_str(),
                title.as_ref().map(PreviewTitle::as_str),
                added.get() as i64
            ],
        ),
    }
}

impl NoteWriter for SqliteStore {
    /// The message, its note and its indexed title (F540) are written
    /// together.
    fn insert_note(&mut self, draft: &NoteDraft) -> Result<MessageId, StoreError> {
        let note = &draft.note;
        let transaction = self.connection.savepoint()?;
        let id = super::insert_row(&transaction, &draft.message())?;
        insert(&transaction, id, note)?;
        let title = note.title().map(PreviewTitle::as_str);
        search::index(&transaction, id, title.unwrap_or_default())?;
        transaction.commit()?;
        id_from_sql(id)
    }

    /// Its title does not change: nothing to index again.
    fn correct_note(&mut self, id: MessageId, outcome: PlaybackOutcome) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE playback_notes SET outcome = ?2
             WHERE message_id = ?1 AND outcome IS NOT NULL",
            params![id_to_sql(id)?, outcome_to_sql(outcome)],
        )?;
        Ok(())
    }
}
