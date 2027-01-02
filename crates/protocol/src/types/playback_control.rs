//! What a client asks about a playback, and why it can be refused (F514 to
//! F524, F536).

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_PLAYBACK_SEARCH_CHARS, PLAYBACK_SEARCH_RESULTS};
use crate::error::ValidationError;
use crate::types::ids::MessageId;
use crate::types::lists::{BoundedList, ListRule};
use crate::types::playback::{PlaybackDuration, PlaybackPosition, PlaybackSpeed, RetryDelay};
use crate::types::preview_text::{PreviewLabel, PreviewTitle};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};
use crate::types::youtube::{PlaylistId, VideoId};

/// What to launch (F515, F518). In JSON:
/// `{"kind":"video","video_id":"…"}`,
/// `{"kind":"playlist","playlist_id":"…"}` or
/// `{"kind":"message","message_id":7}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackTarget {
    /// A video.
    Video {
        /// Video.
        video_id: VideoId,
    },
    /// A playlist: its first entries, as many as the queue takes.
    Playlist {
        /// Playlist.
        playlist_id: PlaylistId,
    },
    /// The video of the link preview of this message ("Watch together").
    Message {
        /// Message of the text channel of the request.
        message_id: MessageId,
    },
}

/// What to do with an entry (F523). In JSON, tagged by `kind`.
///
/// `pause`, `resume` and `seek` carry the position of the requester when the
/// request leaves: a gesture made in the player is only recognized 0.5 to
/// 1.2 s later, and everyone must stop at the image where that person
/// stopped. A button or a command sends the position shown at that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackAction {
    /// Pauses for everyone, at this position.
    Pause {
        /// Where the requester stopped.
        position_ms: PlaybackPosition,
    },
    /// Goes on for everyone, from this position.
    Resume {
        /// Where the requester is.
        position_ms: PlaybackPosition,
    },
    /// Goes to this position; beyond the duration, to the next entry.
    Seek {
        /// Where to go.
        position_ms: PlaybackPosition,
    },
    /// Goes to the next entry.
    Skip,
    /// Removes an entry that waits.
    Remove,
    /// Changes the speed of a video.
    SetSpeed {
        /// New speed.
        speed: PlaybackSpeed,
    },
}

/// What the player of a viewer sees (F534, F536). In JSON, tagged by `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackReport {
    /// The video has really been advancing for a second, or its duration
    /// changed since the last report. A longer video than
    /// `MAX_PLAYBACK_MS` announces that maximum.
    Playing {
        /// Duration said by the player.
        duration_ms: PlaybackDuration,
        /// Position of the player when the report leaves.
        position_ms: PlaybackPosition,
    },
    /// The player refuses to play the video.
    Blocked,
    /// The player shows a live stream.
    Live,
}

/// Rule of [`PlaybackSearch`]: 1 to 100 characters on one line, no edge
/// whitespace, no line separator nor bidirectional control.
#[derive(Debug)]
pub enum PlaybackSearchRule {}
impl TextRule for PlaybackSearchRule {
    const FIELD: &'static str = "text";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PLAYBACK_SEARCH_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Plain;
}

/// Title searched on YouTube (F517).
pub type PlaybackSearch = BoundedText<PlaybackSearchRule>;

/// Result of a search by title (F517).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackResult {
    /// Video.
    pub video_id: VideoId,
    /// Its title.
    pub title: PreviewTitle,
    /// Name of its YouTube channel.
    pub channel: PreviewLabel,
    /// Its duration.
    pub duration_ms: PlaybackDuration,
}

/// Rule of [`PlaybackResults`]: at most 5.
#[derive(Debug)]
pub enum PlaybackResultsRule {}
impl ListRule for PlaybackResultsRule {
    type Item = PlaybackResult;
    const FIELD: &'static str = "results";
    const MIN: usize = 0;
    const MAX: usize = PLAYBACK_SEARCH_RESULTS;
    fn check(_: &[PlaybackResult]) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Results of a search, the best first; empty: nothing found.
pub type PlaybackResults = BoundedList<PlaybackResultsRule>;

/// Why a launch or a search failed (F516, F519, F520, F546). Rights and
/// state have their own error codes. In JSON, tagged by `kind`:
/// `{"kind":"not_found"}`, `{"kind":"youtube_refuses","retry_in_ms":600000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackFailure {
    /// This needs the music program, which the server does not have.
    MusicNotInstalled,
    /// The music program is declared, but absent or out of order.
    MusicUnavailable,
    /// Private or unknown video.
    NotFound,
    /// Its author refuses that it plays outside YouTube.
    NotPlayable,
    /// Live stream.
    Live,
    /// Video reserved for adults.
    AdultsOnly,
    /// Above `MAX_MUSIC_MS` or `MAX_PLAYBACK_MS`.
    TooLong,
    /// The queue, or the share of the member in it, is full.
    QueueFull,
    /// Too many launches or searches in a minute.
    RateLimited,
    /// YouTube refuses the address of the music program, which asks it nothing
    /// more for a while (F564).
    YoutubeRefuses {
        /// Time left before it can be asked again.
        retry_in_ms: RetryDelay,
    },
    /// YouTube does not answer, or anything else that is not said above.
    YoutubeUnavailable,
    /// Allowed when the request was acknowledged, no longer once YouTube
    /// answered: the requester left the voice channel, lost the right to
    /// launch there or to write in the text channel, or one of them is gone.
    NoLongerAllowed,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Why a playback stopped by itself (F549). In JSON: `"music_lost"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStopReason {
    /// The music program has been away for 10 minutes: all the music of the
    /// queue was removed.
    MusicLost,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}
