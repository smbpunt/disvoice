//! Réponses, en français.

use crate::i18n::replies::{ReplyLabel, ReplyText};

pub(crate) fn label(label: ReplyLabel) -> &'static str {
    match label {
        ReplyLabel::Reply => "Répondre",
        ReplyLabel::Deleted => "Message supprimé",
        ReplyLabel::Notice => "Me prévenir quand on répond à mes messages",
        ReplyLabel::TargetGone => {
            "Réponse non envoyée : le message auquel vous répondiez a été supprimé."
        }
    }
}

pub(crate) fn text(text: &ReplyText) -> String {
    match text {
        ReplyText::ReplyingTo(name) => format!("Réponse à {name}"),
    }
}
