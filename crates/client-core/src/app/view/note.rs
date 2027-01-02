//! Note of a playback in the chat (F539): what was launched, by whom, its
//! link, and why it was not played. Written here, in the language of each
//! one; the title is a data of YouTube, drawn character for character.

use disvoice_protocol::{
    ChannelId, ChatMessage, MessageContent, MessageId, PlaybackNote, PlaybackOutcome,
};

use super::super::intent::{Intent, LinkPreviewIntent, PlaybackIntent};
use super::PlayingKind;
use crate::app::playback::{note_address, note_title};
use crate::i18n::{Lang, NotPlayed, PlaybackLabel, PlaybackText};
use crate::servers::ServerId;
use crate::state::ServerState;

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
    /// How many items a playlist added, under the sentence (F563).
    pub added: Option<String>,
    /// While its video plays in a voice channel I see.
    pub video: Option<SeeVideoView>,
}

/// The way to the video that plays, under its note wherever it is shown: in the
/// thread, among the results of a search and the pinned messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeeVideoView {
    /// "Aller voir la vidéo" or "Rejoindre et voir la vidéo".
    pub label: String,
    /// "En cours dans le salon vocal", which one is never said.
    pub state: String,
    /// Leads there, without launching the player.
    pub intent: Intent,
}

impl NoteView {
    /// The note as one text, its link included: what "Copy text" copies.
    pub(super) fn copied(&self) -> String {
        let mut text = format!("{} {}\n{}", self.lead, self.title, self.address);
        for line in self.added.iter().chain(&self.refusal) {
            text.push('\n');
            text.push_str(line);
        }
        text
    }
}

/// The note this message is, if it is one; `video`: that of [`see_video`].
pub(super) fn view(
    message: &ChatMessage,
    video: Option<SeeVideoView>,
    lang: Lang,
) -> Option<NoteView> {
    let MessageContent::Playback(note) = &message.content else {
        return None;
    };
    let name = message.author_nickname.to_string();
    Some(NoteView {
        kind: PlayingKind::of(note.media()),
        lead: match note {
            PlaybackNote::Entry(_) => PlaybackText::NoteLead(note.media(), name),
            PlaybackNote::Playlist(_) => PlaybackText::PlaylistLead(note.media(), name),
        }
        .text(lang),
        title: note_title(note),
        address: note_address(note),
        open: Intent::LinkPreview(LinkPreviewIntent::Ask(message.id)),
        refusal: not_played(note).map(|why| PlaybackText::NotPlayed(why).text(lang)),
        added: added(note).map(|added| added.text(lang)),
        video,
    })
}

/// The way to the video this message is the note of, `voice` being the active
/// voice all servers combined. `None` once the video is over, and for whoever
/// does not see its voice channel.
pub(super) fn see_video(
    (server, state): (ServerId, &ServerState),
    message: MessageId,
    voice: Option<(ServerId, ChannelId)>,
    lang: Lang,
) -> Option<SeeVideoView> {
    let channel = state.video_of_note(message)?;
    let label = if voice == Some((server, channel)) {
        PlaybackLabel::SeeVideo
    } else {
        PlaybackLabel::JoinVideo
    };
    Some(SeeVideoView {
        label: label.text(lang).to_owned(),
        state: PlaybackLabel::InVoiceNow.text(lang).to_owned(),
        intent: Intent::Playback(PlaybackIntent::SeeVideo(server, message)),
    })
}

fn added(note: &PlaybackNote) -> Option<PlaybackText> {
    match note {
        PlaybackNote::Entry(_) => None,
        PlaybackNote::Playlist(playlist) => Some(PlaybackText::PlaylistAdded(playlist.added.get())),
    }
}

fn not_played(note: &PlaybackNote) -> Option<NotPlayed> {
    match note {
        PlaybackNote::Entry(entry) => match entry.outcome {
            PlaybackOutcome::Launched => None,
            PlaybackOutcome::Blocked => Some(NotPlayed::Blocked),
            PlaybackOutcome::Live => Some(NotPlayed::Live),
            PlaybackOutcome::Failed => Some(NotPlayed::Failed),
            PlaybackOutcome::Unknown => Some(NotPlayed::Unknown),
        },
        PlaybackNote::Playlist(_) => None,
    }
}
