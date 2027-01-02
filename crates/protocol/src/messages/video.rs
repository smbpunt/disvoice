//! Messages added by protocol 12: several videos at once, webcams and
//! limits of the videos (F456 to F487).

use serde::{Deserialize, Serialize};

use crate::known::known_list;
use crate::messages::edits::VideoLimitsEdit;
use crate::types::ids::{ChannelId, UserId};
use crate::types::share::{ShareAudio, ShareInfo, ShareSource, ShareStopReason};
use crate::types::video::{VideoKind, VideoLimits, received_limits};
use crate::types::views::{ServedViews, VideoViews, WantedVersions};

/// Message of the server of protocol 12, tagged by the `type` field;
/// carried by `ServerMessage::Video`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VideoEvent {
    /// A share changed source or sound without stopping (F456), sent to
    /// those who see the channel.
    ShareUpdated {
        /// Share, as it now is.
        share: ShareInfo,
    },
    /// A webcam was turned on, sent to those who see the channel.
    WebcamStarted {
        /// Whose webcam.
        user_id: UserId,
        /// Voice channel where it is shown.
        channel_id: ChannelId,
    },
    /// A webcam was turned off, sent to those who see the channel.
    WebcamStopped {
        /// Whose webcam.
        user_id: UserId,
        /// Voice channel where it was shown.
        channel_id: ChannelId,
        /// Reason for stopping.
        reason: ShareStopReason,
    },
    /// Versions of one's own video that someone receives (F468), sent to
    /// its sender only.
    VideoVersionsWanted {
        /// Share or webcam.
        kind: VideoKind,
        /// Versions to encode and send; empty: none, and no sound.
        #[serde(deserialize_with = "known_list")]
        versions: WantedVersions,
    },
    /// The server lowers or raises the videos of a viewer whose connection
    /// is too slow (F487), sent to them only.
    VideoViewsServed {
        /// The views served with less than they ask; a view that is not here
        /// is served as asked, all of them if it is empty.
        #[serde(deserialize_with = "known_list")]
        views: ServedViews,
    },
    /// Who watches a share (F460), sent to its sharer and to the admins who
    /// see the channel, to nobody else.
    ShareWatchers {
        /// Sharer.
        user_id: UserId,
        /// Viewers, paused ones included.
        watchers: Vec<UserId>,
    },
    /// The limits of the videos changed, sent to everyone.
    VideoLimitsChanged {
        /// New limits.
        #[serde(deserialize_with = "received_limits")]
        limits: VideoLimits,
    },
}

/// Request of protocol 12, tagged by the `type` field; carried by
/// `ClientMessage::Video`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VideoRequest {
    /// One's share changes source or sound (F456): neither its viewers nor
    /// its place among the 3 of the channel change.
    UpdateShare {
        /// Whole screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// Turns on one's webcam in one's voice channel (F470).
    StartWebcam,
    /// Turns off one's webcam, or another's for an admin (F477).
    StopWebcam {
        /// Whose webcam.
        user_id: UserId,
    },
    /// Everything one watches (F461, F468): replaces the previous list; empty,
    /// one watches nothing any more.
    SetVideoViews {
        /// Complete list.
        views: VideoViews,
    },
    /// Changes the limits of the videos (admins, F470, F472, F473).
    SetVideoLimits {
        /// New limits; what is left out stays as it is.
        limits: VideoLimitsEdit,
    },
}
