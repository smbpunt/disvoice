//! What the senders send: one stream per version of a video, and the sound
//! of a share.

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{TrackRole, UserId, VideoKind, VideoVersion};
use str0m::media::MediaData;
use tokio::sync::OwnedSemaphorePermit;

use crate::voice::views::VideoId;

/// A version of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Stream {
    pub(crate) video: VideoId,
    pub(crate) version: VideoVersion,
}

impl Stream {
    /// This version of this video of `user`.
    pub(crate) fn of(user: UserId, kind: VideoKind, version: VideoVersion) -> Self {
        let video = VideoId { user, kind };
        Self { video, version }
    }

    /// Track that carries it in the session of its sender.
    pub(crate) fn role(self) -> TrackRole {
        match (self.video.kind, self.version) {
            (VideoKind::Share, VideoVersion::Full) => TrackRole::ShareFull,
            (VideoKind::Share, VideoVersion::Light) => TrackRole::ShareLight,
            (VideoKind::Webcam, VideoVersion::Full) => TrackRole::WebcamFull,
            (VideoKind::Webcam, VideoVersion::Light) => TrackRole::WebcamLight,
        }
    }
}

/// What a sending track carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Content {
    /// Pictures of this version of the video of this kind.
    Picture(VideoKind, VideoVersion),
    /// Sound of the share.
    Sound,
}

impl Content {
    /// `None` for a reception track.
    pub(crate) fn of(role: TrackRole) -> Option<Self> {
        match role {
            TrackRole::ShareFull => Some(Self::Picture(VideoKind::Share, VideoVersion::Full)),
            TrackRole::ShareLight => Some(Self::Picture(VideoKind::Share, VideoVersion::Light)),
            TrackRole::ShareAudio => Some(Self::Sound),
            TrackRole::WebcamFull => Some(Self::Picture(VideoKind::Webcam, VideoVersion::Full)),
            TrackRole::WebcamLight => Some(Self::Picture(VideoKind::Webcam, VideoVersion::Light)),
            TrackRole::View { .. } | TrackRole::ViewAudio { .. } => None,
        }
    }
}

/// A frame on its way to the router.
#[derive(Debug)]
pub(super) struct Incoming {
    pub(super) frame: Arc<MediaData>,
    /// When its last packet arrived: the limits judge the pace of the sender,
    /// not the delay of the router.
    pub(super) at: Instant,
    /// Its place in the queue, given back once it is read.
    pub(super) place: OwnedSemaphorePermit,
}
