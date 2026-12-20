//! Notifications, in English.

use crate::i18n::notifications::{NotifyLabel, NotifyText};
use crate::notify::Level;

pub(crate) fn label(label: NotifyLabel) -> &'static str {
    match label {
        NotifyLabel::System => "System notifications",
        NotifyLabel::DefaultLevel => "Default level",
        NotifyLabel::Everyone => "Notify me for @tous",
        NotifyLabel::Replies => "Notify me when someone replies to my messages",
        NotifyLabel::HidePreview => "Hide the preview",
        NotifyLabel::QuietSounds => "Mute message sounds when the system is in \"Do not disturb\"",
        NotifyLabel::Granted => "Allowed by the system.",
        NotifyLabel::Undetermined => "Not allowed by the system yet.",
        NotifyLabel::Denied => "Notifications are blocked by the system.",
        NotifyLabel::Unavailable => "Unavailable on this system.",
        NotifyLabel::OpenSettings => "Open the system settings",
        NotifyLabel::Menu => "Notifications",
        NotifyLabel::Level(level) => match level {
            Level::All => "All",
            Level::Mentions => "Mentions only",
            Level::Nothing => "Nothing",
        },
        NotifyLabel::NewMessage => "New message",
    }
}

pub(crate) fn text(text: &NotifyText) -> String {
    match text {
        NotifyText::DirectPlace(server) => format!("{server} · direct message"),
    }
}
