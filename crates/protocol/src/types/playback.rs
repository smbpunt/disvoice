//! What a voice channel plays (F514 to F543): a piece of music or a YouTube
//! video, its clock and the queue that follows.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_PLAYBACK_MS, MAX_PLAYBACK_QUEUE, MAX_PLAYBACK_VOLUME};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::{ChannelId, Id, UserId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::preview_text::PreviewTitle;
use crate::types::text::Nickname;
use crate::types::youtube::VideoId;

/// Marker of the identifiers of the entries of a queue.
#[derive(Debug)]
pub enum PlaybackEntryMarker {}

/// Identifier of an entry, the current one or one that waits: every request
/// about an entry carries it, so a request that comes too late touches
/// nothing else. Never used twice until the server restarts.
pub type PlaybackEntryId = Id<PlaybackEntryMarker>;

/// How an entry is played. In JSON: `"music"` or `"video"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMedia {
    /// Sound alone, sent by the server like a voice (F544).
    Music,
    /// Official YouTube player, in each client (F530).
    Video,
}

/// Who can launch music or a video in a voice channel (F541), apart from the
/// right to share. In JSON: `"everyone"`, `"admins"` or `"nobody"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackPolicy {
    /// Any participant of the channel; default value.
    #[default]
    Everyone,
    /// Admins only.
    Admins,
    /// Nobody, admins included.
    Nobody,
}

/// Speed of a video (F523); music always plays at 1. In JSON, the four
/// strings `"1"`, `"1.25"`, `"1.5"` and `"2"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlaybackSpeed {
    /// 1; default value.
    #[default]
    #[serde(rename = "1")]
    Normal,
    /// 1.25.
    #[serde(rename = "1.25")]
    Faster,
    /// 1.5.
    #[serde(rename = "1.5")]
    Fast,
    /// 2.
    #[serde(rename = "2")]
    Double,
}

impl PlaybackSpeed {
    /// The four speeds, from the slowest.
    pub const ALL: [Self; 4] = [Self::Normal, Self::Faster, Self::Fast, Self::Double];

    /// Speed in percent: 100, 125, 150 or 200.
    pub fn percent(self) -> u32 {
        match self {
            Self::Normal => 100,
            Self::Faster => 125,
            Self::Fast => 150,
            Self::Double => 200,
        }
    }
}

/// Rule of [`PlaybackVolume`]: 0 to 100 percent.
#[derive(Debug)]
pub enum PlaybackVolumeRule {}
impl RangeRule for PlaybackVolumeRule {
    const FIELD: &'static str = "volume";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_PLAYBACK_VOLUME;
}

/// Volume of the playback for the whole channel (F526), in percent; each
/// person has their own on top, which stays in their client.
pub type PlaybackVolume = BoundedInt<PlaybackVolumeRule>;

/// 100 %, the volume of a queue that starts (F526).
impl Default for BoundedInt<PlaybackVolumeRule> {
    fn default() -> Self {
        Self::constant(MAX_PLAYBACK_VOLUME)
    }
}

/// Rule of [`PlaybackPosition`]: 0 to 12 h.
#[derive(Debug)]
pub enum PlaybackPositionRule {}
impl RangeRule for PlaybackPositionRule {
    const FIELD: &'static str = "position_ms";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_PLAYBACK_MS;
}

/// Position in an entry, in milliseconds. It can go beyond the duration of
/// the entry (F523).
pub type PlaybackPosition = BoundedInt<PlaybackPositionRule>;

/// Rule of [`PlaybackDuration`]: 1 ms to 12 h.
#[derive(Debug)]
pub enum PlaybackDurationRule {}
impl RangeRule for PlaybackDurationRule {
    const FIELD: &'static str = "duration_ms";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_PLAYBACK_MS;
}

/// Duration of an entry, in milliseconds (F519).
pub type PlaybackDuration = BoundedInt<PlaybackDurationRule>;

/// What the current entry is doing. In JSON: `"waiting"`, `"loading"`,
/// `"paused"` or `"playing"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    /// A video nobody watches (F534), or music whose program is lost
    /// (F549): it stays where it is, without time limit for a video.
    Waiting,
    /// Someone opened the player, or the music is being fetched; nothing
    /// plays yet.
    Loading,
    /// Paused for everyone.
    Paused,
    /// Playing.
    Playing,
}

/// Clock of the current entry, held by the server (F534). The position is
/// that of the moment the message leaves: the client anchors it on its own
/// clock when the message arrives, and no wall-clock time travels. Only
/// `playing` makes it advance, at `speed`; the other states keep both, so
/// that whoever arrives knows where and how it will go on.
///
/// In JSON: `{"state":"playing","position_ms":61000,"speed":"1.25"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlaybackClock {
    /// What the entry is doing.
    pub state: PlaybackState,
    /// Where it is.
    pub position_ms: PlaybackPosition,
    /// Speed, applied while it plays; always 1 for music.
    pub speed: PlaybackSpeed,
}

/// Who launched an entry (F522). The nickname travels too: this person can
/// have left the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackRequester {
    /// User.
    pub user_id: UserId,
    /// Their nickname when the message leaves.
    pub nickname: Nickname,
}

/// Entry of a queue. The text channel where it was launched is not told
/// (F543).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackEntry {
    /// Identifier.
    pub entry_id: PlaybackEntryId,
    /// Music or video.
    pub media: PlaybackMedia,
    /// What is played.
    pub video_id: VideoId,
    /// Its title, cleaned by the server.
    pub title: PreviewTitle,
    /// Who launched it.
    pub requester: PlaybackRequester,
    /// Its duration; `null`: not known yet. The field is required.
    #[serde(deserialize_with = "Option::deserialize")]
    pub duration_ms: Option<PlaybackDuration>,
}

/// Entry being played, or about to be. In JSON, the fields of
/// [`PlaybackEntry`] and `clock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentPlayback {
    /// The entry.
    #[serde(flatten)]
    pub entry: PlaybackEntry,
    /// Where it is.
    pub clock: PlaybackClock,
}

/// Current entry of a voice channel, in the snapshot of the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPlayback {
    /// Voice channel.
    pub channel_id: ChannelId,
    /// Its current entry.
    pub current: CurrentPlayback,
}

/// Rule of [`PlaybackQueue`]: at most 49 entries, each once.
#[derive(Debug)]
pub enum PlaybackQueueRule {}
impl ListRule for PlaybackQueueRule {
    type Item = PlaybackEntry;
    const FIELD: &'static str = "entries";
    const MIN: usize = 0;
    const MAX: usize = MAX_PLAYBACK_QUEUE - 1;
    fn check(items: &[PlaybackEntry]) -> Result<(), ValidationError> {
        unique_by(items, |entry| entry.entry_id, Self::FIELD)
    }
}

/// Entries that wait, in the order they will play: the current one is not
/// among them (F519).
pub type PlaybackQueue = BoundedList<PlaybackQueueRule>;

/// Rule of [`PlaybackCount`]: 1 to 50.
#[derive(Debug)]
pub enum PlaybackCountRule {}
impl RangeRule for PlaybackCountRule {
    const FIELD: &'static str = "count";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_PLAYBACK_QUEUE as u64;
}

/// Number of entries added to a queue or removed from it.
pub type PlaybackCount = BoundedInt<PlaybackCountRule>;

impl PlaybackCount {
    /// A single entry.
    pub const ONE: Self = Self::constant(1);
}

/// Rule of [`QueuePlace`]: 0 to 49.
#[derive(Debug)]
pub enum QueuePlaceRule {}
impl RangeRule for QueuePlaceRule {
    const FIELD: &'static str = "position";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_PLAYBACK_QUEUE as u64 - 1;
}

/// Place of a new entry (F519): 0, it is the current one; 1, the next one.
pub type QueuePlace = BoundedInt<QueuePlaceRule>;
