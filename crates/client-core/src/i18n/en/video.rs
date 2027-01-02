//! Webcam, in English.

use crate::i18n::video::{WebcamLabel, WebcamText};

pub(crate) fn label(label: WebcamLabel) -> &'static str {
    match label {
        WebcamLabel::NoLongerAllowed => "Webcams are no longer allowed in this channel",
        WebcamLabel::StoppedByAdmin => "A moderator turned off your webcam",
        WebcamLabel::StoppedByServer => "The server turned off your webcam",
        WebcamLabel::CameraGone => "The camera is no longer available: webcam off",
        WebcamLabel::PreviewGone => "The chosen camera is no longer available",
        WebcamLabel::LinkLost => "Webcam off: video link lost",
        WebcamLabel::LimitReached => "this channel already has all its webcams",
        WebcamLabel::Forbidden => "this channel does not allow you to",
        WebcamLabel::JoinFirst => "join the voice channel first, or turn off your webcam",
        WebcamLabel::NoCamera => "no camera on this system",
        WebcamLabel::AccessDenied => "access to the camera is denied in the system settings",
        WebcamLabel::CameraBusy => "another application is already using it",
        WebcamLabel::CameraMissing => "it is no longer plugged in",
        WebcamLabel::Hide => "Hide the webcam",
        WebcamLabel::Show => "Show the webcam",
        WebcamLabel::TurnOff => "Turn off",
        WebcamLabel::HideAll => "Hide the webcams",
        WebcamLabel::ShowAll => "Show the webcams",
        WebcamLabel::NotShown => "Webcam cannot be shown",
        WebcamLabel::Retry => "Try again",
        WebcamLabel::ViewRefused => "the server refused to send it",
    }
}

pub(crate) fn text(text: &WebcamText) -> String {
    match text {
        WebcamText::Refused(reason) => format!("Webcam refused: {reason}"),
        WebcamText::StopFailed(reason) => format!("Cannot turn off the webcam: {reason}"),
        WebcamText::OpenFailed(reason) => format!("Cannot open the camera: {reason}"),
        WebcamText::ChangeRefused(reason) => {
            format!("Cannot change it, your webcam goes on as before: {reason}")
        }
        WebcamText::TooLarge(cap) => format!(
            "Image too large for the bitrate allowed to webcams ({cap} kbit/s): \
             nothing is sent. Choose a lower definition."
        ),
        WebcamText::On(name) => format!("{name}'s webcam is on"),
        WebcamText::OpenInWindow(name) => format!("{name}'s webcam is open in a window"),
        WebcamText::NotShown(reason) => format!("Webcam cannot be shown: {reason}"),
        WebcamText::Interrupted(reason) => format!("Webcam off: {reason}"),
    }
}
