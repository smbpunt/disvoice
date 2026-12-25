//! Webcam (F456, F469 to F476): refusals, failures, and what turned it off.

use super::{Lang, Translated, en, fr};
use crate::media::CameraError;

/// Short label of the webcam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebcamLabel {
    /// Camera chosen outside voice.
    JoinVoice,
    /// Camera chosen without the right of the channel (F469).
    NotAllowed,
    /// Right withdrawn while the camera was on (F469).
    NoLongerAllowed,
    /// Turned off by an admin (F477).
    StoppedByAdmin,
    /// Camera unplugged or taken away while it was filming for the channel.
    CameraGone,
    /// Same, in the launcher.
    PreviewGone,
    /// Video link lost for good.
    LinkLost,
    /// Refusal: the channel has all its webcams (F470).
    LimitReached,
    /// Refusal: the right of the channel (F469).
    Forbidden,
    /// Refusal: outside voice, or already on.
    JoinFirst,
    /// Reason: no camera on this system.
    NoCamera,
    /// Reason: access refused in the settings of the system (F449).
    AccessDenied,
    /// Reason: camera taken by another application (F449).
    CameraBusy,
    /// Reason: camera unplugged (F449).
    CameraMissing,
}

impl From<CameraError> for WebcamLabel {
    fn from(error: CameraError) -> Self {
        match error {
            CameraError::Denied => Self::AccessDenied,
            CameraError::Busy => Self::CameraBusy,
            CameraError::Gone => Self::CameraMissing,
        }
    }
}

impl WebcamLabel {
    /// Text in the language asked for.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::video::label(self),
            Lang::En => en::video::label(self),
        }
    }

    /// Text in each language, for a message kept before it is shown.
    pub fn translated(self) -> Translated {
        Translated::new(|lang| self.text(lang).to_owned())
    }
}

/// Sentence about the webcam, with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebcamText {
    /// Turning on refused.
    Refused(String),
    /// Turning off refused.
    StopFailed(String),
    /// Camera that does not open.
    OpenFailed(String),
    /// Another camera or setting refused: the previous one goes on (F456).
    ChangeRefused(String),
    /// Webcam that had to stop.
    Interrupted(String),
}

impl WebcamText {
    /// Text in the language asked for.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::video::text(self),
            Lang::En => en::video::text(self),
        }
    }
}
