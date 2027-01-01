//! Direct messages, in English.

use crate::i18n::direct::{DirectLabel, DirectText};

pub(crate) fn label(label: DirectLabel) -> &'static str {
    match label {
        DirectLabel::Section => "Direct messages",
        DirectLabel::Empty => "No direct messages.",
        DirectLabel::More => "See more",
        DirectLabel::Hide => "Hide",
        DirectLabel::SendDirect => "Send a direct message",
        DirectLabel::YouPrefix => "You: ",
        DirectLabel::Block => "Block",
        DirectLabel::Unblock => "Unblock",
        DirectLabel::BlockedTitle => "Blocked members",
        DirectLabel::NoneBlocked => "No blocked members.",
        DirectLabel::RefuseDirect => "Refuse direct messages",
        DirectLabel::ReadOnly => "You cannot send direct messages on this server.",
    }
}

pub(crate) fn text(text: &DirectText) -> String {
    match text {
        DirectText::Participants(count) => format!("Participants · {count}"),
        DirectText::WritePlaceholder(nickname) => format!("Message {nickname}"),
        DirectText::Place(server, conversation) => format!("{server} · {conversation}"),
        DirectText::YouBlocked(nickname) => format!("You blocked {nickname}."),
        DirectText::CannotWrite(nickname) => format!("You can no longer write to {nickname}."),
        DirectText::Refuses(nickname) => format!("{nickname} does not accept direct messages."),
    }
}
