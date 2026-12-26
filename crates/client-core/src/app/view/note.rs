//! Note of a playback in the chat (F539): what was launched, by whom, its
//! link, and why it was not played. Written here, in the language of each
//! one; the title is a data of YouTube, drawn character for character.

use disvoice_protocol::{ChatMessage, MessageContent, PlaybackOutcome};

use super::super::intent::{Intent, LinkPreviewIntent};
use super::PlayingKind;
use crate::app::playback::watch_address;
use crate::i18n::{Lang, NotPlayed, PlaybackText};

/// Sentence of a note, in the place of the text of its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteView {
    /// Music or video, for its pictogram.
    pub kind: PlayingKind,
    /// « Vidéo demandée par alice : », before the title.
    pub lead: String,
    /// Title, the one clickable part.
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
        kind: PlayingKind::of(note.media),
        lead: PlaybackText::NoteLead(note.media, name).text(lang),
        title: note.title.as_str().to_owned(),
        address: watch_address(&note.video_id),
        open: Intent::LinkPreview(LinkPreviewIntent::Ask(message.id)),
        refusal: match note.outcome {
            PlaybackOutcome::Played => None,
            PlaybackOutcome::Blocked => Some(NotPlayed::Blocked),
            PlaybackOutcome::Live => Some(NotPlayed::Live),
            PlaybackOutcome::Failed => Some(NotPlayed::Failed),
        }
        .map(|why| PlaybackText::NotPlayed(why).text(lang)),
    })
}
