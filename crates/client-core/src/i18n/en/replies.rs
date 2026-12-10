//! Réponses, en anglais.

use crate::i18n::replies::{ReplyLabel, ReplyText};

pub(crate) fn label(label: ReplyLabel) -> &'static str {
    match label {
        ReplyLabel::Reply => "Reply",
        ReplyLabel::Deleted => "Message deleted",
        ReplyLabel::Notice => "Notify me when someone replies to my messages",
        ReplyLabel::TargetGone => "Reply not sent: the message you were replying to was deleted.",
    }
}

pub(crate) fn text(text: &ReplyText) -> String {
    match text {
        ReplyText::ReplyingTo(name) => format!("Replying to {name}"),
    }
}
