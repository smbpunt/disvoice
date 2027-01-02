//! Messages of the server on the music and the YouTube videos of a voice
//! channel (F514 to F546), added by protocol 14 and reshaped by protocol 15:
//! a channel plays both at once, each with its queue.

use serde::{Deserialize, Serialize};

use crate::companion::{CompanionFault, CompanionVersion};
use crate::types::ids::ChannelId;
use crate::types::playback::{CurrentPlayback, PlaybackMedia};
use crate::types::playback_control::{PlaybackFailure, PlaybackResults, PlaybackStopReason};
use crate::types::playback_queue::{PlaybackCount, PlaybackQueueChange, QueuePlace};
use crate::types::profile::FeatureState;
use crate::types::values::RequestId;

/// Message on music and videos, tagged by the `type` field;
/// carried by `ServerMessage::Playback`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaybackEvent {
    /// The music or the video of a voice channel changed, sent to those who
    /// see the channel (F543); one message of each to whoever joins it, and to
    /// answer `fetch_playback`.
    PlaybackChanged {
        /// Voice channel.
        channel_id: ChannelId,
        /// Which of the two; the other one is not concerned.
        media: PlaybackMedia,
        /// Current entry; `null`: none any more. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        current: Option<CurrentPlayback>,
    },
    /// What waits in a queue of a voice channel changed, sent to its
    /// participants and to the admins (F543). Whoever joins it, or asks with
    /// `fetch_playback`, gets both queues whole: `replaced`, then `added`. A
    /// change of a queue never received whole is to be ignored.
    PlaybackQueueChanged {
        /// Voice channel.
        channel_id: ChannelId,
        /// Queue of the music, or of the videos.
        media: PlaybackMedia,
        /// What changed.
        change: PlaybackQueueChange,
    },
    /// Entries were removed without anyone asking for it, sent once to the
    /// participants of the channel (F549). Only its music stops that way.
    PlaybackStopped {
        /// Voice channel.
        channel_id: ChannelId,
        /// Why.
        reason: PlaybackStopReason,
        /// How many entries, the current one included.
        removed: PlaybackCount,
    },
    /// A launch succeeded, to the requester only (F519).
    PlaybackQueued {
        /// Request `start_playback`.
        request_id: RequestId,
        /// Place of the first entry added.
        position: QueuePlace,
        /// Entries added.
        added: PlaybackCount,
        /// Entries asked for: the length of the playlist, or 1.
        requested: u32,
    },
    /// A launch or a search failed, to the requester only (F520).
    PlaybackFailed {
        /// Request `start_playback` or `search_playback`.
        request_id: RequestId,
        /// Why.
        reason: PlaybackFailure,
    },
    /// Answer to `search_playback`, to the requester only (F517).
    PlaybackSearchResults {
        /// Answered request.
        request_id: RequestId,
        /// Results.
        results: PlaybackResults,
    },
    /// State of the function and of the music program, to the admins:
    /// answer to `get_playback_status`, and after every change (F546).
    PlaybackStatus {
        /// Music and videos switched on or off (F542).
        state: FeatureState,
        /// Music program.
        companion: CompanionState,
    },
}

/// State of the music program, as shown to an admin (F546). In JSON, tagged
/// by `state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CompanionState {
    /// The configuration declares no key.
    NotConfigured,
    /// Declared, but not connected.
    Absent,
    /// Connected and working.
    Ready {
        /// Its version.
        version: CompanionVersion,
        /// Version of its `yt-dlp`.
        yt_dlp: CompanionVersion,
    },
    /// Connected, but something is wrong.
    Degraded {
        /// Its version.
        version: CompanionVersion,
        /// Version of its `yt-dlp`; `null`: it has none. The field is
        /// required.
        #[serde(deserialize_with = "Option::deserialize")]
        yt_dlp: Option<CompanionVersion>,
        /// What is wrong.
        reason: CompanionFault,
    },
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}
