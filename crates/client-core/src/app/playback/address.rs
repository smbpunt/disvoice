//! Address of what was played, for whoever wants to open it in their browser
//! (F539).

use disvoice_protocol::{EntryNote, PlaybackNote, PlaylistNote};

/// Page of a video or of a playlist on YouTube, written from its identifier
/// alone.
pub(crate) fn note_address(note: &PlaybackNote) -> String {
    match note {
        PlaybackNote::Entry(EntryNote { video_id, .. }) => {
            format!("https://www.youtube.com/watch?v={}", video_id.as_str())
        }
        PlaybackNote::Playlist(PlaylistNote { playlist_id, .. }) => {
            let id = playlist_id.as_str();
            format!("https://www.youtube.com/playlist?list={id}")
        }
    }
}

/// What a note calls what was launched: its title, or its address when
/// YouTube gave no name to a playlist (F563).
pub(crate) fn note_title(note: &PlaybackNote) -> String {
    let title = note.title().map(|title| title.as_str().to_owned());
    title.unwrap_or_else(|| note_address(note))
}
