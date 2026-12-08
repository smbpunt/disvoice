//! Partage d'écran, en anglais.

use disvoice_protocol::ShareSource;

use crate::i18n::share::{ShareLabel, ShareText};
use crate::i18n::{ErrorText, Lang};
use crate::media::{Definition, Smoothness};

pub(crate) fn label(label: ShareLabel) -> &'static str {
    match label {
        ShareLabel::SourceKind(ShareSource::Screen) => "Screen",
        ShareLabel::SourceKind(ShareSource::Window) => "Window",
        ShareLabel::Own(ShareSource::Screen) => "You are sharing your screen",
        ShareLabel::Own(ShareSource::Window) => "You are sharing a window",
        ShareLabel::ShareButton => "Share your screen or a window",
        ShareLabel::AlreadySharing => "Already sharing",
        ShareLabel::Announcing => "Announcing the share…",
        ShareLabel::SilentSource => "No sound: the system does not capture this source's sound",
        ShareLabel::ChooseInSystem => "Choose the screen or window in the system window",
        ShareLabel::Opening => "Opening the source…",
        ShareLabel::Definition(Definition::FullHd) => "Resolution: 1080p",
        ShareLabel::Definition(Definition::Source) => "Resolution: Source (up to 1440p)",
        ShareLabel::Smoothness(Smoothness::Standard) => "Frame rate: 30 fps",
        ShareLabel::Smoothness(Smoothness::Fluid) => "Frame rate: Smooth (60 fps)",
        ShareLabel::Minimized => " · minimized: restore it to show it",
        ShareLabel::RequestingImage => "Requesting the image…",
        ShareLabel::Silent => "No sound",
        ShareLabel::VolumeSlider => "Share volume",
        ShareLabel::ExitFullscreen => "Exit full screen",
        ShareLabel::Fullscreen => "Full screen",
        ShareLabel::JoinVoiceToShare => "Join a voice channel to share your screen",
        ShareLabel::JoinVoiceToWatch => "Join the share's voice channel to watch it",
        ShareLabel::NoLongerAllowed => "Screen sharing is no longer allowed in this channel",
        ShareLabel::SourceClosed => "The shared source was closed: share stopped",
        ShareLabel::SendingLinkLost => "Share interrupted: video link lost",
        ShareLabel::WatchingLinkLost => "Watched share interrupted: video link lost",
        ShareLabel::LimitReached => "three shares are already running in this channel",
        ShareLabel::Forbidden => "this channel's sharing permission does not allow you to share",
        ShareLabel::JoinFirst => "join the voice channel first, or stop your current share",
        ShareLabel::Ended => "this share has stopped",
        ShareLabel::JoinSharerVoice => "join this share's voice channel",
        ShareLabel::SourceLost => "source lost",
        ShareLabel::VideoLinkFailed => "video link unavailable",
        ShareLabel::NoDecoder => "no video decoder on this system",
        ShareLabel::DecoderInterrupted => "decoder interrupted",
        ShareLabel::PickerInterrupted => "picker interrupted",
    }
}

pub(crate) fn text(text: &ShareText) -> String {
    match text {
        ShareText::Unavailable(reason) => format!(
            "Screen sharing unavailable: {}",
            ErrorText::ShareUnavailable(*reason).text(Lang::En)
        ),
        ShareText::TooLarge(cap) => {
            let cap = cap.map_or_else(String::new, |mbps| format!(" ({mbps} Mbit/s)"));
            format!(
                "Image too large for the bitrate allowed by the server{cap}: nothing is sent. \
                 Share a smaller window or switch to 1080p."
            )
        }
        ShareText::SharedBy(Some(ShareSource::Window), name) => format!("{name}'s window"),
        ShareText::SharedBy(Some(ShareSource::Screen) | None, name) => format!("{name}'s screen"),
        ShareText::WindowTitle(name) => format!("{name} — screen share"),
        ShareText::OpenInWindow(name) => format!("{name}'s share is open in a window"),
        ShareText::Sharing(name, ShareSource::Screen) => format!("{name} is sharing their screen"),
        ShareText::Sharing(name, ShareSource::Window) => format!("{name} is sharing a window"),
        ShareText::Refused(reason) => format!("Share refused: {reason}"),
        ShareText::StopFailed(reason) => format!("Cannot stop the share: {reason}"),
        ShareText::WatchFailed(reason) => format!("Cannot watch this share: {reason}"),
        ShareText::Interrupted(reason) => format!("Share interrupted: {reason}"),
        ShareText::PickFailed(reason) => format!("Cannot share this source: {reason}"),
        ShareText::ViewFailed(reason) => format!("Cannot display the share: {reason}"),
    }
}
