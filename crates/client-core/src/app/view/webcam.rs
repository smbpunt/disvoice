//! One's own webcam on screen: where the camera of the launcher and the one of
//! the channel stand. Their images are apart ([`crate::app::CameraImages`]),
//! what went wrong is in the banner.

use super::super::model::AppModel;
use super::super::model::webcam::{Filming, Preview};

/// Camera of the launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraPreviewView {
    /// None.
    #[default]
    Off,
    /// Being opened.
    Opening,
    /// Seen by the user alone.
    Open,
    /// It already films for the channel: the image shown is the one sent.
    Shared,
}

/// Webcam in the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebcamSendingView {
    /// Off.
    #[default]
    Off,
    /// Announced, not accepted yet.
    Starting,
    /// On.
    On,
    /// On, its camera or its definition changing: the last image goes on.
    Changing,
}

/// One's own webcam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WebcamView {
    /// Camera of the launcher.
    pub preview: CameraPreviewView,
    /// Webcam in the channel.
    pub sending: WebcamSendingView,
    /// "Share" can be clicked for the camera chosen.
    pub can_share: bool,
}

pub(super) fn view(model: &AppModel) -> WebcamView {
    let webcam = &model.webcam;
    WebcamView {
        preview: match webcam.preview {
            Preview::Off => CameraPreviewView::Off,
            Preview::Opening(_) => CameraPreviewView::Opening,
            Preview::Open(_) => CameraPreviewView::Open,
            Preview::Shared(_) => CameraPreviewView::Shared,
        },
        sending: match &webcam.filming {
            Filming::Off => WebcamSendingView::Off,
            Filming::Announcing { .. } => WebcamSendingView::Starting,
            Filming::Live { change: None, .. } => WebcamSendingView::On,
            Filming::Live {
                change: Some(_), ..
            } => WebcamSendingView::Changing,
        },
        can_share: webcam.can_share(),
    }
}
