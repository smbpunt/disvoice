//! Messages privés, en français (F323, F325, F378, mot pour mot).

use crate::i18n::direct::{DirectLabel, DirectText};

pub(crate) fn label(label: DirectLabel) -> &'static str {
    match label {
        DirectLabel::Section => "Messages privés",
        DirectLabel::Empty => "Aucun message privé.",
        DirectLabel::More => "Voir plus",
        DirectLabel::Hide => "Masquer",
        DirectLabel::SendDirect => "Envoyer un message privé",
        DirectLabel::YouPrefix => "Vous : ",
    }
}

pub(crate) fn text(text: &DirectText) -> String {
    match text {
        DirectText::Participants(count) => format!("Participants · {count}"),
        DirectText::WritePlaceholder(nickname) => format!("Écrire à {nickname}"),
        DirectText::Place(server, conversation) => format!("{server} · {conversation}"),
    }
}
