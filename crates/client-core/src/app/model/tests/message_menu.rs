//! Actions of a message (F226, F227): the same permitted list for the
//! hover bar and the menu, by role, author, pin and connection; one menu
//! at a time, closed by a choice, Escape (before everything else of the
//! chat), a channel change or the deletion of its message; "Copy
//! text" gives the text as written.

mod closing;

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ChatMessage, MessageBody, PinState};

use super::pins::{SERVER, chat, opened, shown};
use super::replies::created;
use super::{ANNONCES, BOB, Harness, ME, channel, message, message_id};
use crate::app::arming::ArmTarget;
use crate::app::intent::{Intent, MessageMenuIntent, PinIntent, ReactIntent, ReplyIntent};
use crate::app::view::MessageAction::{self, CopyText, Delete, Edit, Pin, React, Reply, Unpin};
use crate::app::view::{ActionEffect, MessageActionView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

/// Entries of the menu of message `id`, read with the menu open; the menu
/// is closed again.
pub(super) fn menu(harness: &mut Harness, id: u64) -> Vec<MessageActionView> {
    open(harness, id);
    let entries = shown(harness, id).menu.expect("menu open");
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Close));
    entries
}

/// Actions offered on message `id`, in menu order.
pub(super) fn offered(harness: &mut Harness, id: u64) -> Vec<MessageAction> {
    menu(harness, id).iter().map(|entry| entry.action).collect()
}

/// Actions of the hover bar of message `id`.
fn bar(harness: &Harness, id: u64) -> Vec<MessageAction> {
    shown(harness, id)
        .bar
        .iter()
        .map(|entry| entry.action)
        .collect()
}

/// Action sent by the entry `action` of the menu of message `id`.
fn sent(harness: &mut Harness, id: u64, action: MessageAction) -> Intent {
    match menu(harness, id).into_iter().find(|a| a.action == action) {
        Some(MessageActionView {
            effect: ActionEffect::Send(intent),
            ..
        }) => intent,
        other => panic!("{action:?}: {other:?}"),
    }
}

fn open(harness: &mut Harness, id: u64) {
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Open(message_id(id))));
}

/// Messages whose menu is open.
fn open_on(harness: &Harness) -> Vec<u64> {
    chat(harness)
        .messages
        .iter()
        .filter(|shown| shown.menu_open())
        .map(|shown| shown.id.get())
        .collect()
}

/// Message `id` of bob, pinned.
fn pinned(id: u64) -> ChatMessage {
    ChatMessage {
        pin: PinState::Pinned,
        ..message(id, ANNONCES, BOB)
    }
}

/// F33, F206, F211, F227: a member reacts, replies and copies any
/// message, and edits and deletes only theirs.
#[test]
fn a_member_gets_edit_and_delete_on_their_own_message_only() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    created(&mut harness, pinned(202));
    assert_eq!(
        offered(&mut harness, 201),
        [React, Reply, Edit, CopyText, Delete]
    );
    assert_eq!(offered(&mut harness, 160), [React, Reply, CopyText]);
    assert_eq!(offered(&mut harness, 202), [React, Reply, CopyText]);
}

/// F34, F217: an admin pins or unpins and deletes any message, and edits
/// only their own; each entry sends the existing action.
#[test]
fn an_admin_pins_unpins_and_deletes_any_message() {
    let mut harness = opened(Role::Admin);
    created(&mut harness, pinned(202));
    created(&mut harness, message(203, ANNONCES, ME));
    let other = menu(&mut harness, 160);
    let mut effects: Vec<ActionEffect> = other.iter().map(|a| a.effect.clone()).collect();
    let id = message_id(160);
    let Some(ActionEffect::Confirm(delete)) = effects.pop() else {
        panic!("deleting takes two presses");
    };
    let target = ArmTarget::Message(SERVER, channel(ANNONCES), id);
    assert_eq!((delete.target, delete.label), (target, "Supprimer".into()));
    assert_eq!(
        effects,
        [
            ActionEffect::Send(Intent::React(ReactIntent::OpenForMessage(id))),
            ActionEffect::Send(Intent::Reply(ReplyIntent::Start(id))),
            ActionEffect::Send(Intent::Pins(PinIntent::Pin(id))),
            ActionEffect::Copy("message 160".into()),
        ]
    );
    let labels: Vec<&str> = other.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Réagir",
            "Répondre",
            "Épingler",
            "Copier le texte",
            "Supprimer"
        ]
    );
    let pinned = menu(&mut harness, 202);
    let actions: Vec<_> = pinned.iter().map(|a| a.action).collect();
    assert_eq!(actions, [React, Reply, Unpin, CopyText, Delete]);
    assert_eq!(pinned[2].label, "Désépingler");
    assert_eq!(
        pinned[2].effect,
        ActionEffect::Send(Intent::Pins(PinIntent::Unpin(message_id(202))))
    );
    assert_eq!(
        offered(&mut harness, 203),
        [React, Reply, Edit, Pin, CopyText, Delete]
    );
}

/// F206, F211: offline, reacting and replying are gone from the bar and
/// the menu; copying, editing and deleting stay as before.
#[test]
fn offline_drops_react_and_reply() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    assert_eq!(offered(&mut harness, 201), [Edit, CopyText, Delete]);
    assert_eq!(bar(&harness, 201), [Edit]);
    assert_eq!(offered(&mut harness, 160), [CopyText]);
    assert!(bar(&harness, 160).is_empty());
}

/// F226: the bar shows the first entries of the menu (React, Reply,
/// Edit), the same entries in the same order; a closed menu has no list.
#[test]
fn the_bar_is_the_head_of_the_menu() {
    let mut harness = opened(Role::Admin);
    created(&mut harness, message(201, ANNONCES, ME));
    for (id, head) in [(201, 3), (160, 2)] {
        let bar = shown(&harness, id).bar;
        assert!(shown(&harness, id).menu.is_none());
        assert_eq!(bar, menu(&mut harness, id)[..head]);
    }
    assert_eq!(bar(&harness, 201), [React, Reply, Edit]);
}

/// F227: "Copy text" gives the text as written, formatting signs
/// and spoilers included, to every reader; only the message whose menu is
/// open carries it, and the menu then closes.
#[test]
fn copy_text_gives_the_text_as_written() {
    let mut harness = opened(Role::Member);
    let written = "**gras** _penché_ ||secret|| `code` <https://exemple.fr>";
    let formatted = ChatMessage {
        content: disvoice_protocol::MessageContent::text(MessageBody::new(written).unwrap()),
        ..message(201, ANNONCES, BOB)
    };
    created(&mut harness, formatted);
    open(&mut harness, 201);
    assert_eq!(open_on(&harness), [201], "a live message has its menu");
    let entries = shown(&harness, 201).menu.expect("menu open");
    let copy = entries.iter().find(|a| a.action == CopyText);
    assert_eq!(
        copy.map(|a| &a.effect),
        Some(&ActionEffect::Copy(written.into()))
    );
    let carried = chat(&harness)
        .messages
        .iter()
        .flat_map(|shown| shown.bar.iter().chain(shown.menu.iter().flatten()))
        .filter(|a| matches!(a.effect, ActionEffect::Copy(_)))
        .count();
    assert_eq!(carried, 1, "only the open menu carries a text");
    // What the interface sends once the text is on the clipboard.
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Close));
    assert!(open_on(&harness).is_empty());
}
