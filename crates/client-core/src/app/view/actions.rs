//! Actions of a message (F226, F227), decided here once for the hover bar
//! and for the menu: an action the reader may not take is in neither. The
//! rights are those of F33, F34, F206, F211 and F217, unchanged; the
//! server stays the judge.

use disvoice_protocol::{ChannelId, ChatMessage, PinState};

use super::super::arming::ArmTarget;
use super::super::intent::{Intent, PinIntent, ReactIntent, ReplyIntent};
use super::super::model::AppModel;
use super::{ConfirmView, MessageView};
use crate::i18n::{
    ActionLabel, CommonLabel, GestureLabel, Lang, LinkPreviewLabel, PinsLabel, ReactionText,
    ReplyLabel,
};
use crate::servers::ServerId;
use crate::state::{Authority, Entry};

/// Action offered on a message, in the order of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageAction {
    /// Opens the emoji picker for a reaction (F206).
    React,
    /// Shows the "Reply to {nickname}" band (F211).
    Reply,
    /// Edits one's own message (F33).
    Edit,
    /// Pins the message, for an admin (F217).
    Pin,
    /// Unpins a pinned message, for an admin (F217).
    Unpin,
    /// Copies the text as written, for every reader (F227).
    CopyText,
    /// Removes the preview of its link: its author, or an admin (F394).
    RemovePreview,
    /// Deletes one's own message, or any message for an admin (F33, F34).
    Delete,
}

impl MessageAction {
    /// Also in the hover bar, before "…" (F226).
    pub fn in_bar(self) -> bool {
        match self {
            Self::React | Self::Reply | Self::Edit => true,
            Self::Pin | Self::Unpin | Self::CopyText | Self::RemovePreview | Self::Delete => false,
        }
    }

    /// Set apart at the end of the menu, in red (F226).
    pub fn is_destructive(self) -> bool {
        match self {
            Self::RemovePreview | Self::Delete => true,
            Self::React | Self::Reply | Self::Edit | Self::Pin | Self::Unpin | Self::CopyText => {
                false
            }
        }
    }
}

/// An action of a message, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageActionView {
    /// Which action: the interface picks its icon.
    pub action: MessageAction,
    /// Menu entry text, and tooltip in the bar.
    pub label: String,
    /// What a click does.
    pub effect: ActionEffect,
}

/// What a click on an action does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionEffect {
    /// Sends this action to the model.
    Send(Intent),
    /// Puts this text on the clipboard, the text of the message as written
    /// (F227), then closes the menu
    /// ([`MessageMenuIntent::Close`](super::super::intent::MessageMenuIntent::Close)).
    Copy(String),
    /// Takes two presses (F570): the entry says so, the menu stays open.
    Confirm(ConfirmView),
}

impl MessageView {
    /// The menu of this message is open: its bar stays shown (F226).
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }
}

/// What the actions of a message depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Standing {
    /// The server of the message is connected.
    pub(super) online: bool,
    /// The reader wrote the message.
    pub(super) own: bool,
    /// What the reader may do to others' messages in this place.
    pub(super) authority: Authority,
    /// Can the place take more: not where its composer is replaced
    /// (F332, F336).
    pub(super) entry: Entry,
    /// Pin of the message.
    pub(super) pin: PinState,
    /// It shows a preview that the reader may remove (F394, F395).
    pub(super) preview: bool,
}

/// Actions permitted on a message, in menu order: the rules of F33, F34,
/// F206, F211 and F217 as they were before F226, plus "Copy text"
/// for every reader (F227); in a conversation, every participant pins and
/// nobody deletes another's message (F316, F326). Reacting and replying
/// need the connection; the five-emoji limit is the picker's (F209).
pub(super) fn permitted(standing: Standing) -> Vec<MessageAction> {
    let Standing {
        online,
        own,
        authority,
        entry,
        pin,
        preview,
    } = standing;
    let open = entry == Entry::Open;
    let pin = match pin {
        PinState::Pinned => MessageAction::Unpin,
        PinState::Unpinned => MessageAction::Pin,
    };
    [
        (MessageAction::React, online && open),
        (MessageAction::Reply, online && open),
        (MessageAction::Edit, own && open),
        (
            pin,
            authority.pins() && (open || pin == MessageAction::Unpin),
        ),
        (MessageAction::CopyText, true),
        (MessageAction::RemovePreview, preview),
        (MessageAction::Delete, own || authority.moderates()),
    ]
    .into_iter()
    .filter_map(|(action, allowed)| allowed.then_some(action))
    .collect()
}

/// Actions of `message` on screen, with their text and their effect: the
/// bar always (the head of the permitted list), the whole list only while
/// the menu is open. The menu alone offers "Copy text": only the
/// message whose menu is open carries its text, and a message without
/// text (files only) does not offer it.
pub(super) fn views(
    model: &AppModel,
    (chat, message): ((ServerId, ChannelId), &ChatMessage),
    shown: &str,
    standing: Standing,
    menu_open: bool,
) -> (Vec<MessageActionView>, Option<Vec<MessageActionView>>) {
    let has_text = !shown.is_empty();
    let mut permitted = permitted(standing);
    permitted.retain(|action| *action != MessageAction::CopyText || has_text);
    // The note of a playback is not edited (F540).
    let is_text = message.content.as_text().is_some();
    permitted.retain(|action| *action != MessageAction::Edit || is_text);
    let view = |action| MessageActionView {
        action,
        label: label(action, model.lang()),
        effect: effect(model, action, (chat, message), shown),
    };
    let bar = permitted
        .iter()
        .copied()
        .filter(|action| action.in_bar())
        .map(view)
        .collect();
    let menu = menu_open.then(|| permitted.into_iter().map(view).collect());
    (bar, menu)
}

/// Text of an action: the existing label of each action, and the new one
/// of "Copy text".
fn label(action: MessageAction, lang: Lang) -> String {
    match action {
        MessageAction::React => ReactionText::React.text(lang),
        MessageAction::Reply => ReplyLabel::Reply.text(lang).to_owned(),
        MessageAction::Edit => CommonLabel::Edit.text(lang).to_owned(),
        MessageAction::Pin => PinsLabel::Pin.text(lang).to_owned(),
        MessageAction::Unpin => PinsLabel::Unpin.text(lang).to_owned(),
        MessageAction::CopyText => ActionLabel::CopyText.text(lang).to_owned(),
        MessageAction::RemovePreview => LinkPreviewLabel::Remove.text(lang).to_owned(),
        MessageAction::Delete => CommonLabel::Delete.text(lang).to_owned(),
    }
}

/// What a click does: the existing action of each entry; copying is done
/// by the interface, of the displayed text (F281).
fn effect(
    model: &AppModel,
    action: MessageAction,
    ((server, channel), message): ((ServerId, ChannelId), &ChatMessage),
    shown: &str,
) -> ActionEffect {
    let id = message.id;
    let lang = model.lang();
    let twice = |target, question: GestureLabel, hint: &str| {
        let texts = (label(action, lang), question.text(lang), hint);
        ActionEffect::Confirm(model.confirm_view(target, (&texts.0, texts.1, texts.2)))
    };
    let intent = match action {
        MessageAction::React => Intent::React(ReactIntent::OpenForMessage(id)),
        MessageAction::Reply => Intent::Reply(ReplyIntent::Start(id)),
        MessageAction::Edit => Intent::StartEdit(id),
        MessageAction::Pin => Intent::Pins(PinIntent::Pin(id)),
        MessageAction::Unpin => Intent::Pins(PinIntent::Unpin(id)),
        MessageAction::CopyText => {
            return ActionEffect::Copy(shown.to_owned());
        }
        MessageAction::RemovePreview => {
            let hint = LinkPreviewLabel::RemoveHint.text(lang);
            let target = ArmTarget::Preview(server, channel, id);
            return twice(target, GestureLabel::RemoveQuestion, hint);
        }
        MessageAction::Delete => {
            let hint = ActionLabel::DeleteHint.text(lang);
            let target = ArmTarget::Message(server, channel, id);
            return twice(target, GestureLabel::DeleteQuestion, hint);
        }
    };
    ActionEffect::Send(intent)
}

#[cfg(test)]
mod tests;
