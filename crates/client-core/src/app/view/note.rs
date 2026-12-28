//! Note of a playback in the chat (F539): what was launched, by whom, its
//! link, and why it was not played. Written here, in the language of each
//! one; the title is a data of YouTube, drawn character for character.

use disvoice_protocol::{ChatMessage, MessageContent, PlaybackNote, PlaybackOutcome};

use super::super::intent::{Intent, LinkPreviewIntent};
use super::PlayingKind;
use crate::app::playback::{note_address, note_title};
use crate::i18n::{Lang, NotPlayed, PlaybackText};

/// Sentence of a note, in the place of the text of its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteView {
    /// Music or video, for its pictogram.
    pub kind: PlayingKind,
    /// « Vidéo demandée par alice : », before the title.
    pub lead: String,
    /// Title, the one clickable part; the address of a playlist without a
    /// name.
    pub title: String,
    /// Its address on YouTube, in the tooltip of the title.
    pub address: String,
    /// Click on the title: the warning before the browser opens (F387).
    pub open: Intent,
    /// Why it was not played, under the sentence.
    pub refusal: Option<String>,
}

impl NoteView {
    /// The note as one text, its link included: what "Copy text" copies.
    pub(super) fn copied(&self) -> String {
        let mut text = format!("{} {}\n{}", self.lead, self.title, self.address);
        if let Some(refusal) = &self.refusal {
            text.push('\n');
            text.push_str(refusal);
        }
        text
    }
}

/// The note this message is, if it is one.
pub(super) fn view(message: &ChatMessage, lang: Lang) -> Option<NoteView> {
    let MessageContent::Playback(note) = &message.content else {
        return None;
    };
    let name = message.author_nickname.to_string();
    Some(NoteView {
        kind: PlayingKind::of(note.media()),
        lead: PlaybackText::NoteLead(note.media(), name).text(lang),
        title: note_title(note),
        address: note_address(note),
        open: Intent::LinkPreview(LinkPreviewIntent::Ask(message.id)),
        refusal: not_played(note).map(|why| PlaybackText::NotPlayed(why).text(lang)),
    })
}

fn not_played(note: &PlaybackNote) -> Option<NotPlayed> {
    match note {
        PlaybackNote::Entry(entry) => match entry.outcome {
            PlaybackOutcome::Launched => None,
            PlaybackOutcome::Blocked => Some(NotPlayed::Blocked),
            PlaybackOutcome::Live => Some(NotPlayed::Live),
            PlaybackOutcome::Failed => Some(NotPlayed::Failed),
        },
        PlaybackNote::Playlist(_) => None,
    }
}
