//! Values of the connection of the music program.

use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_COMPANION_VERSION_CHARS, MAX_MUSIC_FRAMES, MAX_SOURCE_TEXT_CHARS, MUSIC_BLOCK_FRAMES,
    PLAYBACK_PAGE_SIZE, PLAYBACK_SEARCH_RESULTS,
};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::lists::{BoundedList, ListRule};
use crate::types::playback::{PlaybackDuration, RetryDelay};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};
use crate::types::youtube::VideoId;

/// Rule of [`CompanionVersion`]: 1 to 64 characters among
/// `A-Z a-z 0-9 . _ -`, neither starting nor ending with `.`.
#[derive(Debug)]
pub enum CompanionVersionRule {}
impl TextRule for CompanionVersionRule {
    const FIELD: &'static str = "version";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_COMPANION_VERSION_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Handle;
}

/// Version of the program (`0.14.0-beta.2`) or of its `yt-dlp`
/// (`2026.12.20.232815`).
pub type CompanionVersion = BoundedText<CompanionVersionRule>;

/// Rule of [`SourceText`]: 1 to 200 characters on one line, not
/// whitespace-only.
#[derive(Debug)]
pub enum SourceTextRule {}
impl TextRule for SourceTextRule {
    const FIELD: &'static str = "source_text";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_SOURCE_TEXT_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Title or channel name as YouTube gives it. The server cleans it like the
/// texts of a link preview before anyone sees it.
pub type SourceText = BoundedText<SourceTextRule>;

/// Piece of music opened by the server, which chooses its number and never
/// uses it twice on a connection. In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StreamId(pub u32);

/// Rule of [`MusicFrameIndex`]: up to the number of frames of the longest
/// piece of music.
#[derive(Debug)]
pub enum MusicFrameIndexRule {}
impl RangeRule for MusicFrameIndexRule {
    const FIELD: &'static str = "frame";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_MUSIC_FRAMES;
}

/// Rank of a frame in its piece of music, 0 for the first: 50 per second.
pub type MusicFrameIndex = BoundedInt<MusicFrameIndexRule>;

/// Rule of [`BlockLength`]: 1 to 50.
#[derive(Debug)]
pub enum BlockLengthRule {}
impl RangeRule for BlockLengthRule {
    const FIELD: &'static str = "count";
    const MIN: u64 = 1;
    const MAX: u64 = MUSIC_BLOCK_FRAMES as u64;
}

/// Number of frames asked for at once: one second at most.
pub type BlockLength = BoundedInt<BlockLengthRule>;

/// Result of a search, as the program found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundVideo {
    /// Video.
    pub video_id: VideoId,
    /// Title.
    pub title: SourceText,
    /// YouTube channel.
    pub channel: SourceText,
    /// Duration.
    pub duration_ms: PlaybackDuration,
}

/// Rule of [`FoundVideos`]: at most 5.
#[derive(Debug)]
pub enum FoundVideosRule {}
impl ListRule for FoundVideosRule {
    type Item = FoundVideo;
    const FIELD: &'static str = "results";
    const MIN: usize = 0;
    const MAX: usize = PLAYBACK_SEARCH_RESULTS;
    fn check(_: &[FoundVideo]) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Results of a search, the best first, without live streams nor videos
/// longer than `MAX_PLAYBACK_MS`.
pub type FoundVideos = BoundedList<FoundVideosRule>;

/// Entry of a playlist, as the program read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedVideo {
    /// Video.
    pub video_id: VideoId,
    /// Title.
    pub title: SourceText,
    /// Duration; `null`: the playlist gives none, as for a private or
    /// deleted video. The field is required.
    #[serde(deserialize_with = "Option::deserialize")]
    pub duration_ms: Option<PlaybackDuration>,
}

/// Rule of [`ListedVideos`]: at most 50. A playlist can hold the same video
/// twice.
#[derive(Debug)]
pub enum ListedVideosRule {}
impl ListRule for ListedVideosRule {
    type Item = ListedVideo;
    const FIELD: &'static str = "videos";
    const MIN: usize = 0;
    const MAX: usize = PLAYBACK_PAGE_SIZE;
    fn check(_: &[ListedVideo]) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Entries of a playlist, in its order, private and deleted ones included, as
/// one message holds them. Live streams and those longer than
/// `MAX_PLAYBACK_MS` are left out.
pub type ListedVideos = BoundedList<ListedVideosRule>;

/// Why the program could not answer a request. In JSON, tagged by `kind`:
/// `{"kind":"not_found"}`, `{"kind":"address_refused","retry_in_ms":600000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionFailure {
    /// Private or unknown video or playlist.
    NotFound,
    /// YouTube refuses to give it, for this country for example.
    NotPlayable,
    /// Live stream.
    Live,
    /// Video reserved for adults.
    AdultsOnly,
    /// Longer than `MAX_PLAYBACK_MS`, or than `MAX_MUSIC_MS` for a stream.
    TooLong,
    /// No sound at all, or not in Opus frames of 20 ms.
    UnsupportedAudio,
    /// YouTube refuses the address of this machine: nothing more is asked of
    /// it for a while (F564).
    AddressRefused {
        /// Time left before it can be asked again.
        retry_in_ms: RetryDelay,
    },
    /// YouTube does not answer, or refuses the link of a sound.
    YoutubeUnavailable,
    /// Anything else, `yt-dlp` stopped by its limits included.
    Internal,
}

/// What is wrong with the program, for the admin (F546). In JSON, tagged by
/// `kind`: `{"kind":"disk_full"}`,
/// `{"kind":"youtube_refuses","retry_in_ms":600000}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompanionFault {
    /// No `yt-dlp` yet: it could not be downloaded.
    ExtractorMissing,
    /// `yt-dlp` does not manage to read YouTube any more.
    ExtractorBroken,
    /// YouTube refuses the address of this machine (F564).
    YoutubeRefuses {
        /// Time left before it can be asked again.
        retry_in_ms: RetryDelay,
    },
    /// The last update of `yt-dlp` failed; the previous one still runs.
    UpdateFailed,
    /// No room left for the sounds.
    DiskFull,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Is the program able to work (F546)? In JSON, tagged by `state`: `"ready"`
/// or `"degraded"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionHealth {
    /// Everything works.
    Ready {
        /// Version of `yt-dlp`.
        yt_dlp: CompanionVersion,
    },
    /// Something is wrong.
    Degraded {
        /// Version of `yt-dlp`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        yt_dlp: Option<CompanionVersion>,
        /// What is wrong.
        reason: CompanionFault,
    },
}

/// Why the server refuses the program. In JSON: the name in `snake_case`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionRefusal {
    /// Protocol version of the program under the oldest one that the server
    /// accepts: the program is to be updated.
    UnsupportedVersion,
    /// This key is not the one the admin declared, or none is declared.
    UnknownKey,
    /// The signature is wrong: another key, or an intercepted connection.
    InvalidSignature,
    /// Too many failures from this address.
    TooManyAttempts,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}
