//! Message left in the chat by an entry that played or was refused (F539):
//! data only, each client writes the sentence in its own language.

use serde::{Deserialize, Serialize};

use crate::types::playback::PlaybackMedia;
use crate::types::preview_text::PreviewTitle;
use crate::types::youtube::VideoId;

/// How the entry ended up in the chat. In JSON: `"played"`, `"blocked"`,
/// `"live"` or `"failed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackOutcome {
    /// It did play.
    Played,
    /// YouTube refuses to play it here (F536).
    Blocked,
    /// It is a live stream (F520).
    Live,
    /// The music could not be fetched.
    Failed,
}

/// The message of an entry: what was launched, and what became of it. Its
/// author is the person who launched it; the voice channel is never named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackNote {
    /// Music or video.
    pub media: PlaybackMedia,
    /// What was launched.
    pub video_id: VideoId,
    /// Its title.
    pub title: PreviewTitle,
    /// What became of it.
    pub outcome: PlaybackOutcome,
}
