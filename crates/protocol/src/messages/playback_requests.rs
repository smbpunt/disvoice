//! Requests on the music and the YouTube videos of a voice channel (F514 to
//! F546, F562). The client reads the commands and sends typed
//! requests: the server interprets no text of a message.

use serde::{Deserialize, Serialize};

use crate::types::ids::ChannelId;
use crate::types::playback::{PlaybackEntryId, PlaybackMedia, PlaybackPolicy};
use crate::types::playback_control::{
    PlaybackAction, PlaybackReport, PlaybackSearch, PlaybackTarget,
};
use crate::types::profile::FeatureState;

/// Request on music and videos, tagged by the `type` field; carried by
/// `ClientMessage::Playback`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlaybackRequest {
    // --- Launch (F514 to F520) ---
    /// Launches music or a video in one's voice channel, that of the
    /// session. The `ack` is immediate; then `playback_queued` or
    /// `playback_failed`.
    StartPlayback {
        /// Text channel where the message of the entry goes (F539).
        text_channel_id: ChannelId,
        /// Music or video.
        media: PlaybackMedia,
        /// What to launch.
        target: PlaybackTarget,
    },
    /// Searches a title on YouTube (F517); after the `ack`,
    /// `playback_search_results` or `playback_failed`.
    SearchPlayback {
        /// Searched title.
        text: PlaybackSearch,
    },

    // --- Control (F522 to F524, F562) ---
    /// Acts on an entry; without effect if it is over or, but for `remove`,
    /// not the current one.
    ControlPlayback {
        /// Entry.
        entry_id: PlaybackEntryId,
        /// What to do.
        action: PlaybackAction,
    },
    /// Makes an entry that waits play right before another one of its queue
    /// (admins, F562). Without effect if either is over or the current one, or
    /// if they are not in the same queue: a rank would name another entry as
    /// soon as one ends.
    MovePlaybackEntry {
        /// Entry to move.
        entry_id: PlaybackEntryId,
        /// The one it is to play right before; `null`: at the end. The field
        /// is required.
        #[serde(deserialize_with = "Option::deserialize")]
        before: Option<PlaybackEntryId>,
    },
    /// Removes the entries that wait in a queue: all of them for an admin,
    /// one's own for a member (F524).
    ClearPlaybackQueue {
        /// Voice channel.
        channel_id: ChannelId,
        /// Queue of the music, or of the videos.
        media: PlaybackMedia,
    },
    /// Stops the music or the video, its queue included (admins, F524).
    StopPlayback {
        /// Voice channel.
        channel_id: ChannelId,
        /// Which of the two.
        media: PlaybackMedia,
    },

    // --- Player of a video (F530 to F536) ---
    /// The player of the session really shows this video.
    WatchPlayback {
        /// Entry.
        entry_id: PlaybackEntryId,
    },
    /// The player of the session is removed.
    UnwatchPlayback {
        /// Entry.
        entry_id: PlaybackEntryId,
    },
    /// What the player of the session sees.
    ReportPlayback {
        /// Entry.
        entry_id: PlaybackEntryId,
        /// What it sees.
        report: PlaybackReport,
    },

    // --- State and settings ---
    /// Asks for the state and the queue of a channel where one is, or of any
    /// for an admin; answered by `playback_changed` and
    /// `playback_queue_changed`, for the music and for the video.
    FetchPlayback {
        /// Voice channel.
        channel_id: ChannelId,
    },
    /// Sets who can launch in a voice channel (admins, F541).
    SetChannelPlayback {
        /// Voice channel.
        channel_id: ChannelId,
        /// New right.
        policy: PlaybackPolicy,
    },
    /// Switches music and videos on or off for the whole server (admins,
    /// F542).
    SetPlaybackEnabled {
        /// New state.
        state: FeatureState,
    },
    /// Asks for `playback_status` (admins, F546).
    GetPlaybackStatus,
}
