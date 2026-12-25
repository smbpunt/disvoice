//! Launcher, in English.

use crate::i18n::launcher::{LauncherLabel, webcam_definition};
use crate::media::{Definition, Smoothness};

pub(crate) fn label(label: LauncherLabel) -> &'static str {
    match label {
        LauncherLabel::Title => "Share",
        LauncherLabel::OpenButton => "Share",
        LauncherLabel::OpenHint => "Share a screen, an application or your webcam",
        LauncherLabel::MenuButton => "Manage",
        LauncherLabel::MenuHint => "Stop, change or add a share",
        LauncherLabel::StopScreen => "Stop the screen",
        LauncherLabel::StopWindow => "Stop the application",
        LauncherLabel::StopWebcam => "Stop the webcam",
        LauncherLabel::Change => "Change the source or the quality",
        LauncherLabel::AddWebcam => "Add the webcam",
        LauncherLabel::AddShare => "Share a screen or an application",
        LauncherLabel::WebcamStarting => "Turning on the webcam…",
        LauncherLabel::WebcamOn => "Your webcam is on",
        LauncherLabel::Screens => "Screens",
        LauncherLabel::Windows => "Applications",
        LauncherLabel::Cameras => "Cameras",
        LauncherLabel::NothingChosen => {
            "What you choose will show here. Nothing is sent before “Share”."
        }
        LauncherLabel::OpeningSource => "Opening the source…",
        LauncherLabel::OpeningCamera => "Opening the camera…",
        LauncherLabel::ChoosingScreen => "Choose the screen in the system window",
        LauncherLabel::ChoosingWindow => "Choose the application in the system window",
        LauncherLabel::SourceGone => "This source is gone: choose another one",
        LauncherLabel::SearchingSources => "Looking for sources…",
        LauncherLabel::NoScreen => "No screen to share.",
        LauncherLabel::NoWindow => "No open application to share.",
        LauncherLabel::NoCamera => "No camera plugged in.",
        LauncherLabel::ChooseScreen => "Choose a screen…",
        LauncherLabel::ChooseWindow => "Choose an application…",
        LauncherLabel::SystemSource => "Chosen screen",
        LauncherLabel::SystemWindow => "Chosen application",
        LauncherLabel::AccessDenied => {
            "The system denies access to the camera. Allow Disvoice in its settings, then come back here."
        }
        LauncherLabel::AccessNotAsked => {
            "The first time you click a camera, the system will ask you for access."
        }
        LauncherLabel::OpenSettings => "Open the system settings",
        LauncherLabel::NoCamerasHere => "Webcam unavailable on this system",
        LauncherLabel::ShareNotAllowed => "You are not allowed to share a screen in this channel",
        LauncherLabel::WebcamNotAllowed => {
            "You are not allowed to turn on your webcam in this channel"
        }
        LauncherLabel::Starting => "Your share is starting: one moment",
        LauncherLabel::Next => "Next",
        LauncherLabel::Back => "Back",
        LauncherLabel::Share => "Share",
        LauncherLabel::DefinitionTitle => "Resolution",
        LauncherLabel::PaceTitle => "Frame rate",
        LauncherLabel::Sound => "Share the sound",
        LauncherLabel::NoSound => "The system does not capture this source's sound",
        LauncherLabel::Definition(Definition::Hd) => "720p",
        LauncherLabel::Definition(Definition::FullHd) => "1080p",
        LauncherLabel::Definition(Definition::Source) => "Source (up to 1440p)",
        LauncherLabel::Smoothness(Smoothness::Standard) => "30 fps",
        LauncherLabel::Smoothness(Smoothness::Fluid) => "60 fps",
        LauncherLabel::WebcamDefinition(definition) => webcam_definition(definition),
    }
}
