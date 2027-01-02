//! What a voice channel plays (F514 to F543): a piece of music, a YouTube
//! video, or one of each, and their clocks. The queues are in
//! `playback_queue`.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_PLAYBACK_MS, MAX_YOUTUBE_WAIT_MS};
use crate::known::Named;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::{ChannelId, Id, MessageId, UserId};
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

/// How an entry is played: a voice channel has a queue of each, apart (F519,
/// F521). In JSON: `"music"` or `"video"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMedia {
    /// Sound alone, sent by the server like a voice (F544).
    Music,
    /// Official YouTube player, in each client (F530).
    Video,
}

impl PlaybackMedia {
    /// Both, in the order a channel is told of them.
    pub const ALL: [Self; 2] = [Self::Music, Self::Video];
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
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl PlaybackSpeed {
    /// The four speeds, from the slowest.
    pub const ALL: [Self; 4] = [Self::Normal, Self::Faster, Self::Fast, Self::Double];

    /// Speed in percent: 100, 125, 150 or 200; 100 for an unknown one, which
    /// the next position told by the server corrects.
    pub fn percent(self) -> u32 {
        match self {
            Self::Normal | Self::Unknown => 100,
            Self::Faster => 125,
            Self::Fast => 150,
            Self::Double => 200,
        }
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
    /// A video nobody watches (F534): it stays where it is, without time
    /// limit. Also the music of a channel that has just emptied (F525).
    Waiting,
    /// Someone opened the player, or the music is being fetched; nothing
    /// plays yet.
    Loading,
    /// Paused for everyone.
    Paused,
    /// Playing.
    Playing,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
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

/// Entry of a queue. The message that carries it says whether it is music or
/// a video, once for all its entries: a queue never mixes them (F519). The
/// text channel where it was launched is not told (F543).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackEntry {
    /// Identifier.
    pub entry_id: PlaybackEntryId,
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

/// Rule of [`RetryDelay`]: 1 ms to 30 minutes.
#[derive(Debug)]
pub enum RetryDelayRule {}
impl RangeRule for RetryDelayRule {
    const FIELD: &'static str = "retry_in_ms";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_YOUTUBE_WAIT_MS;
}

/// Time left before YouTube can be asked again (F564), in milliseconds, when
/// the message leaves.
pub type RetryDelay = BoundedInt<RetryDelayRule>;

/// Why a piece of music is held back (F549, F564), apart from the pause that
/// a person asks for; its clock is then `paused`. In JSON:
/// `{"kind":"refused","retry_in_ms":600000}`, `{"kind":"lost"}` or
/// `{"kind":"ready"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaybackHold {
    /// YouTube refuses the address of the music program.
    Refused {
        /// Time left before it can be asked again.
        retry_in_ms: RetryDelay,
    },
    /// The music program is away.
    Lost,
    /// Nothing prevents it any more: someone has to resume it.
    Ready,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Entry being played, or about to be. In JSON, the fields of
/// [`PlaybackEntry`], `clock`, `note` and `hold`, the last two required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentPlayback {
    /// The entry.
    #[serde(flatten)]
    pub entry: PlaybackEntry,
    /// Where it is.
    pub clock: PlaybackClock,
    /// Message of the chat about this entry, or about its playlist (F539,
    /// F563); `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub note: Option<MessageId>,
    /// Why this music is held back; `null`: it is not, and never for a video.
    #[serde(deserialize_with = "Option::deserialize")]
    pub hold: Option<PlaybackHold>,
}

/// Current entry of a voice channel, in the snapshot of the server: a channel
/// has two when it plays music and a video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPlayback {
    /// Voice channel.
    pub channel_id: ChannelId,
    /// Music or video.
    pub media: PlaybackMedia,
    /// Its current entry.
    pub current: CurrentPlayback,
}

impl Named for ChannelPlayback {
    type Word = PlaybackMedia;
    const AT: &'static str = "/media";
}
