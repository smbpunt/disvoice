//! Messages privés, en français (F323, F325, F332, F335, F336, F339,
//! F378, mot pour mot ; « Aucun membre bloqué. » n'est pas dans la spec).

use crate::i18n::direct::{DirectLabel, DirectText};

pub(crate) fn label(label: DirectLabel) -> &'static str {
    match label {
        DirectLabel::Section => "Messages privés",
        DirectLabel::Empty => "Aucun message privé.",
        DirectLabel::More => "Voir plus",
        DirectLabel::Hide => "Masquer",
        DirectLabel::SendDirect => "Envoyer un message privé",
        DirectLabel::YouPrefix => "Vous : ",
        DirectLabel::Block => "Bloquer",
        DirectLabel::Unblock => "Débloquer",
        DirectLabel::BlockedTitle => "Membres bloqués",
        DirectLabel::NoneBlocked => "Aucun membre bloqué.",
        DirectLabel::RefuseDirect => "Refuser les messages privés",
        DirectLabel::ReadOnly => "Vous ne pouvez pas écrire en privé sur ce serveur.",
    }
}

pub(crate) fn text(text: &DirectText) -> String {
    match text {
        DirectText::Participants(count) => format!("Participants · {count}"),
        DirectText::WritePlaceholder(nickname) => format!("Écrire à {nickname}"),
        DirectText::Place(server, conversation) => format!("{server} · {conversation}"),
        DirectText::YouBlocked(nickname) => format!("Vous avez bloqué {nickname}."),
        DirectText::CannotWrite(nickname) => format!("Vous ne pouvez plus écrire à {nickname}."),
        DirectText::Refuses(nickname) => format!("{nickname} n'accepte pas les messages privés."),
    }
}
