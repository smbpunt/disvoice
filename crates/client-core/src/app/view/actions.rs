//! Actions of a message (F226, F227), decided here once for the hover bar
//! and for the menu: an action the reader may not take is in neither. The
//! rights are those of F33, F34, F206, F211 and F217, unchanged; the
//! server stays the judge.

use disvoice_protocol::{ChatMessage, PinState};

use super::super::intent::{Intent, PinIntent, ReactIntent, ReplyIntent};
use super::MessageView;
use crate::i18n::{ActionLabel, CommonLabel, Lang, PinsLabel, ReactionText, ReplyLabel};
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
    /// Deletes one's own message, or any message for an admin (F33, F34).
    Delete,
}

impl MessageAction {
    /// Also in the hover bar, before "…" (F226).
    pub fn in_bar(self) -> bool {
        match self {
            Self::React | Self::Reply | Self::Edit => true,
            Self::Pin | Self::Unpin | Self::CopyText | Self::Delete => false,
        }
    }

    /// Set apart at the end of the menu, in red (F226).
    pub fn is_destructive(self) -> bool {
        match self {
            Self::Delete => true,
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
    message: &ChatMessage,
    shown: &str,
    standing: Standing,
    lang: Lang,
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
        label: label(action, lang),
        effect: effect(action, message, shown),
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
        MessageAction::Delete => CommonLabel::Delete.text(lang).to_owned(),
    }
}

/// What a click does: the existing action of each entry; copying is done
/// by the interface, of the displayed text (F281).
fn effect(action: MessageAction, message: &ChatMessage, shown: &str) -> ActionEffect {
    let id = message.id;
    let intent = match action {
        MessageAction::React => Intent::React(ReactIntent::OpenForMessage(id)),
        MessageAction::Reply => Intent::Reply(ReplyIntent::Start(id)),
        MessageAction::Edit => Intent::StartEdit(id),
        MessageAction::Pin => Intent::Pins(PinIntent::Pin(id)),
        MessageAction::Unpin => Intent::Pins(PinIntent::Unpin(id)),
        MessageAction::CopyText => {
            return ActionEffect::Copy(shown.to_owned());
        }
        MessageAction::Delete => Intent::DeleteMessage(id),
    };
    ActionEffect::Send(intent)
}

#[cfg(test)]
mod tests {
    use super::MessageAction::{CopyText, Delete, Edit, Pin, React, Reply, Unpin};
    use super::*;

    fn standing(online: bool, own: bool, admin: bool, pinned: bool) -> Standing {
        Standing {
            online,
            own,
            authority: if admin {
                Authority::Admin
            } else {
                Authority::Member
            },
            entry: Entry::Open,
            pin: if pinned {
                PinState::Pinned
            } else {
                PinState::Unpinned
            },
        }
    }

    /// F33, F206, F211, F227: a member edits and deletes only their own
    /// messages, and never pins.
    #[test]
    fn a_member_acts_on_their_own_messages_only() {
        assert_eq!(
            permitted(standing(true, true, false, false)),
            [React, Reply, Edit, CopyText, Delete]
        );
        assert_eq!(
            permitted(standing(true, false, false, false)),
            [React, Reply, CopyText]
        );
        assert_eq!(
            permitted(standing(true, false, false, true)),
            [React, Reply, CopyText],
            "a pinned message gives a member nothing more"
        );
    }

    /// F34, F217: an admin deletes and pins any message, and edits only
    /// their own; a pinned message offers "Unpin" instead.
    #[test]
    fn an_admin_pins_and_deletes_any_message() {
        assert_eq!(
            permitted(standing(true, false, true, false)),
            [React, Reply, Pin, CopyText, Delete]
        );
        assert_eq!(
            permitted(standing(true, false, true, true)),
            [React, Reply, Unpin, CopyText, Delete]
        );
        assert_eq!(
            permitted(standing(true, true, true, false)),
            [React, Reply, Edit, Pin, CopyText, Delete]
        );
    }

    /// F316, F326: in a conversation, a participant, admin or member,
    /// pins any message and deletes only their own.
    #[test]
    fn a_participant_pins_and_deletes_only_their_own() {
        use disvoice_protocol::Role;
        for role in [Role::Member, Role::Admin] {
            let direct = |own, pinned| Standing {
                authority: Authority::Participant,
                ..standing(true, own, role == Role::Admin, pinned)
            };
            assert_eq!(
                permitted(direct(false, false)),
                [React, Reply, Pin, CopyText],
                "{role:?}"
            );
            assert_eq!(
                permitted(direct(false, true)),
                [React, Reply, Unpin, CopyText]
            );
            assert_eq!(
                permitted(direct(true, false)),
                [React, Reply, Edit, Pin, CopyText, Delete]
            );
        }
    }

    /// F332, F336, F339: where the composer is replaced, nothing adds to the
    /// place: no reaction, reply, edit nor pin; unpinning, copying and
    /// deleting my message stay.
    #[test]
    fn a_replaced_composer_leaves_only_what_removes() {
        let user = disvoice_protocol::UserId::new(2).unwrap();
        for entry in [
            Entry::Blocked(user),
            Entry::ReadOnly(user),
            Entry::Refused(user),
        ] {
            let closed = |own, pinned| Standing {
                authority: Authority::Participant,
                entry,
                ..standing(true, own, false, pinned)
            };
            assert_eq!(permitted(closed(false, false)), [CopyText]);
            assert_eq!(permitted(closed(false, true)), [Unpin, CopyText]);
            assert_eq!(permitted(closed(true, false)), [CopyText, Delete]);
        }
    }

    /// F206, F211: offline, reacting and replying are gone; the rest stays
    /// as before (the server judges when the connection is back).
    #[test]
    fn offline_drops_react_and_reply() {
        assert_eq!(
            permitted(standing(false, true, false, false)),
            [Edit, CopyText, Delete]
        );
        assert_eq!(
            permitted(standing(false, false, true, true)),
            [Unpin, CopyText, Delete]
        );
        assert_eq!(permitted(standing(false, false, false, false)), [CopyText]);
    }

    /// F226: the bar holds the actions of the menu that come first (React,
    /// Reply, Edit), in the same order; only Delete is set apart.
    #[test]
    fn bar_actions_lead_the_menu_and_only_delete_is_set_apart() {
        let all = [React, Reply, Edit, Pin, Unpin, CopyText, Delete];
        let bar: Vec<_> = all.into_iter().filter(|a| a.in_bar()).collect();
        assert_eq!(bar, [React, Reply, Edit]);
        let apart: Vec<_> = all.into_iter().filter(|a| a.is_destructive()).collect();
        assert_eq!(apart, [Delete]);
        for flags in 0..16_u8 {
            let actions = permitted(standing(
                flags & 1 != 0,
                flags & 2 != 0,
                flags & 4 != 0,
                flags & 8 != 0,
            ));
            let leading = actions.iter().take_while(|a| a.in_bar()).count();
            let in_bar = actions.iter().filter(|a| a.in_bar()).count();
            assert_eq!(leading, in_bar, "{actions:?}");
            assert!(actions.contains(&CopyText), "{actions:?}");
            assert!(
                actions.last().is_some_and(|a| a.is_destructive())
                    || !actions.iter().any(|a| a.is_destructive()),
                "{actions:?}"
            );
        }
    }

    /// F226, F227: every action has its French and English label.
    #[test]
    fn labels_in_french_and_english() {
        let expected = [
            (React, "Réagir", "React"),
            (Reply, "Répondre", "Reply"),
            (Edit, "Modifier", "Edit"),
            (Pin, "Épingler", "Pin"),
            (Unpin, "Désépingler", "Unpin"),
            (CopyText, "Copier le texte", "Copy text"),
            (Delete, "Supprimer", "Delete"),
        ];
        for (action, fr, en) in expected {
            assert_eq!(label(action, Lang::Fr), fr);
            assert_eq!(label(action, Lang::En), en);
        }
    }
}
