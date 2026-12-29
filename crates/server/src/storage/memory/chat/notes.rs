//! Notes of the music and videos in memory (F539).

use disvoice_protocol::{MessageId, PlaybackNote, PlaybackOutcome};

use crate::playback::notes::{NoteDraft, NoteWriter};
use crate::storage::StoreError;
use crate::storage::memory::MemoryStore;

impl NoteWriter for MemoryStore {
    fn insert_note(&mut self, draft: &NoteDraft) -> Result<MessageId, StoreError> {
        self.push_message(&draft.message(), Some(draft.note.clone()))
    }

    fn correct_note(&mut self, id: MessageId, outcome: PlaybackOutcome) -> Result<(), StoreError> {
        let stored = self.messages.iter_mut().find(|message| message.id == id);
        match stored.and_then(|message| message.note.as_mut()) {
            Some(PlaybackNote::Entry(note)) => note.outcome = outcome,
            Some(PlaybackNote::Playlist(_)) | None => {}
        }
        Ok(())
    }
}
