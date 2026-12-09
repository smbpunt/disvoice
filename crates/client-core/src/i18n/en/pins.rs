//! Messages épinglés, en anglais.

use crate::i18n::pins::{PinsLabel, PinsText};

pub(crate) fn label(label: PinsLabel) -> &'static str {
    match label {
        PinsLabel::Pin => "Pin",
        PinsLabel::Unpin => "Unpin",
        PinsLabel::Pinned => "Pinned",
        PinsLabel::Notice => "A message was pinned.",
        PinsLabel::Title => "Pinned messages",
        PinsLabel::Empty => "No pinned messages.",
        PinsLabel::Unavailable => "Pinned messages unavailable. Reopen the list to try again.",
        PinsLabel::LimitReached => "This channel already has 50 pinned messages.",
    }
}

pub(crate) fn text(text: &PinsText) -> String {
    match text {
        PinsText::PinFailed(reason) => format!("Cannot pin: {reason}"),
        PinsText::UnpinFailed(reason) => format!("Cannot unpin: {reason}"),
        PinsText::ListFailed(reason) => format!("Pinned messages unavailable: {reason}"),
    }
}
