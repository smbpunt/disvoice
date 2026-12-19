//! Icon near the clock and window settings, in English.

use crate::i18n::desktop::DesktopLabel;

pub(crate) fn label(label: DesktopLabel) -> &'static str {
    match label {
        DesktopLabel::Open => "Open Disvoice",
        DesktopLabel::MuteMic => "Mute microphone",
        DesktopLabel::UnmuteMic => "Unmute microphone",
        DesktopLabel::MuteSound => "Mute sound",
        DesktopLabel::UnmuteSound => "Unmute sound",
        DesktopLabel::Quit => "Quit",
        DesktopLabel::CloseToTray => "The close button minimizes to the notification area",
        DesktopLabel::Autostart => "Launch Disvoice at session start",
        DesktopLabel::StartMinimized => "Start minimized",
        DesktopLabel::Unavailable => "Unavailable on this system.",
        DesktopLabel::Refused => "The system refused this change.",
    }
}
