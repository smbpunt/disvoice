//! Effects and requests of the outgoing and watched videos: screen share and
//! webcam.

use disvoice_protocol::{ShareAudio, VideoViews, WebcamDefinition};

use crate::media::views::ListNumber;
use crate::media::{CameraKey, PickRequest, ShareQuality, SharedSound, VideoId};
use crate::servers::ServerId;

/// Screen share request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShareRequest {
    /// `start_share`: share announcement.
    Start,
    /// `update_share` (F456): the source or the settings announced are about
    /// to change.
    Update,
    /// Same, back to those that go on: the change could not be made.
    UpdateBack,
    /// `stop_share` of one's own share.
    Stop,
    /// `stop_share` of someone else's share, by an admin (F124).
    StopOther,
    /// `start_webcam` (F470), by the number of this turning on: the answer to a
    /// previous one no longer counts.
    StartWebcam(u64),
    /// `stop_webcam` of one's own webcam.
    StopWebcam,
    /// `stop_webcam` of someone else's webcam, by an admin (F477).
    StopOtherWebcam,
    /// What one watches (`set_video_views`), by the number of the list.
    Views(ListNumber),
}

/// Screen share effect, executed by the engine's share chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareCommand {
    /// Open a source of the list, or the system's picker, and start its
    /// capture at this quality, for the preview of the launcher alone. The
    /// previous one goes on until then.
    Open {
        request: PickRequest,
        quality: ShareQuality,
    },
    /// Capture the source of the preview again, at this quality, instead of
    /// the capture in progress; without one, that of the share in progress,
    /// which goes on.
    Recapture(ShareQuality),
    /// Drop the source of the preview, open or not yet.
    Discard,
    /// Drop the source of the preview alone: the one being opened goes on.
    DropPreview,
    /// "Share": keep the source of the preview for the channel, with or
    /// without its sound, until the `ack` of `start_share` or
    /// `update_share`.
    Announce(ShareAudio),
    /// Link the capture to this server's `screen` session (after the `ack`
    /// of `start_share`).
    Begin(ServerId),
    /// After the `ack` of `update_share`: the source kept replaces the one
    /// that is shared (F456).
    Replace,
    /// The change is refused: drop the source kept for it.
    KeepCurrent,
    /// Link the share and the webcam in progress to a new `screen` session, the
    /// previous one being lost (F476).
    Resume(ServerId),
    /// Stop the capture and encoding of the outgoing share, announced or
    /// linked.
    StopSending,
    /// Receive these views and no other, on an open `screen` session, with the
    /// slots and marks of the `set_video_views` that asks for them: a video
    /// that stays is not interrupted. Before its `ack`, whose refusal is
    /// followed by the previous list.
    Receive { server: ServerId, views: VideoViews },
    /// Receive nothing any more.
    Unwatch,
    /// These watched videos, and no other, are drawn nowhere: their pictures
    /// are not prepared for the screen meanwhile.
    Hide(Vec<VideoId>),
    /// What the viewers of my share hear, of this one and of the next.
    Sound(SharedSound),
    /// The camera, for the launcher or for the channel.
    Webcam(WebcamCommand),
    /// Close the `screen` session, every source and every camera: voice left or
    /// lost.
    Close,
}

/// A camera, and the definition to send it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WebcamChoice {
    pub(crate) camera: CameraKey,
    pub(crate) definition: WebcamDefinition,
}

/// Effect on the cameras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WebcamCommand {
    /// Read the cameras there are and the access the system gives, turning
    /// none on and asking the user nothing (F453).
    List,
    /// Open the settings of the system where that access is given (F449).
    OpenSettings,
    /// Open this camera in the preview of the launcher, instead of the
    /// previous one: nothing of it is sent (F486).
    Preview(WebcamChoice),
    /// Release the camera of the preview, open or not yet.
    EndPreview,
    /// "Share": keep the camera of the preview for the channel, until the
    /// `ack` of `start_webcam`.
    Announce,
    /// Link it to this server's `screen` session, after that `ack`.
    Begin(ServerId),
    /// "Share" while the webcam is on: the camera of the preview replaces the
    /// one that films for the channel.
    Replace,
    /// "Share" on the camera that already films: read it in this definition.
    Retune(WebcamDefinition),
    /// Stop filming for the channel.
    Stop,
}
