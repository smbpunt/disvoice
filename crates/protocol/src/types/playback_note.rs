//! Message left in the chat by an entry whose turn came, or that was refused
//! (F539), or by a playlist (F563): data only, each client writes the sentence
//! in its own language. Its author is the person who launched it; the voice
//! channel is never named.

use serde::{Deserialize, Serialize};

use crate::types::playback::PlaybackMedia;
use crate::types::playback_queue::PlaybackCount;
use crate::types::preview_text::PreviewTitle;
use crate::types::youtube::{PlaylistId, VideoId};

/// How the entry ended up in the chat. In JSON: `"launched"`, `"blocked"`,
/// `"live"` or `"failed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackOutcome {
    /// Its turn came.
    Launched,
    /// YouTube refuses to play it here (F536).
    Blocked,
    /// It is a live stream (F520).
    Live,
    /// The music could not be fetched.
    Failed,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// What the message is about. In JSON, the fields of [`EntryNote`] or those of
/// [`PlaylistNote`]: only the former has a `video_id`, only the latter a
/// `playlist_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlaybackNote {
    /// A piece of music or a video launched alone.
    Entry(EntryNote),
    /// A playlist; its entries leave no message (F563).
    Playlist(PlaylistNote),
}

impl PlaybackNote {
    /// Music or video.
    pub fn media(&self) -> PlaybackMedia {
        match self {
            Self::Entry(note) => note.media,
            Self::Playlist(note) => note.media,
        }
    }

    /// Its title, by which it is searched (F540); a playlist can have none.
    pub fn title(&self) -> Option<&PreviewTitle> {
        match self {
            Self::Entry(note) => Some(&note.title),
            Self::Playlist(note) => note.title.as_ref(),
        }
    }
}

/// The message of an entry: what was launched, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryNote {
    /// Music or video.
    pub media: PlaybackMedia,
    /// What was launched.
    pub video_id: VideoId,
    /// Its title.
    pub title: PreviewTitle,
    /// What became of it.
    pub outcome: PlaybackOutcome,
}

/// The only message of a playlist, once its entries are in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistNote {
    /// As music or as videos.
    pub media: PlaybackMedia,
    /// What was launched.
    pub playlist_id: PlaylistId,
    /// Its name; `null`: not known. The field is required.
    #[serde(deserialize_with = "Option::deserialize")]
    pub title: Option<PreviewTitle>,
    /// Number of entries added.
    pub added: PlaybackCount,
}
