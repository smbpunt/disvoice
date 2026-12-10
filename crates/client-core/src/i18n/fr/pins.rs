//! Messages épinglés, en français.

use crate::i18n::pins::{PinsLabel, PinsText};

pub(crate) fn label(label: PinsLabel) -> &'static str {
    match label {
        PinsLabel::Pin => "Épingler",
        PinsLabel::Unpin => "Désépingler",
        PinsLabel::Pinned => "Épinglé",
        PinsLabel::Notice => "Un message a été épinglé.",
        PinsLabel::Title => "Messages épinglés",
        PinsLabel::Empty => "Aucun message épinglé.",
        PinsLabel::Unavailable => {
            "Messages épinglés indisponibles. Rouvrez la liste pour réessayer."
        }
        PinsLabel::LimitReached => "Ce canal a déjà 50 messages épinglés.",
    }
}

pub(crate) fn text(text: &PinsText) -> String {
    match text {
        PinsText::PinFailed(reason) => format!("Épinglage impossible : {reason}"),
        PinsText::UnpinFailed(reason) => format!("Désépinglage impossible : {reason}"),
        PinsText::ListFailed(reason) => format!("Messages épinglés indisponibles : {reason}"),
    }
}
