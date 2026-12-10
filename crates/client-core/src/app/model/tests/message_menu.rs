//! Actions of a message (F226, F227): the same permitted list for the
//! hover bar and the menu, by role, author, pin and connection; one menu
//! at a time, closed by a choice, Escape (before everything else of the
//! chat), a channel change or the deletion of its message; "Copier le
//! texte" gives the text as written.

use std::time::Duration;

use disvoice_protocol::{ChatMessage, MessageBody, PinState, Role, ServerMessage};

use super::pins::{SERVER, chat, opened, shown};
use super::replies::created;
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, channel, message, message_id};
use crate::app::intent::{
    Field, HoverSpot, Intent, MessageMenuIntent, PinIntent, PointerMove, ReactIntent, ReplyIntent,
};
use crate::app::view::MessageAction::{self, CopyText, Delete, Edit, Pin, React, Reply, Unpin};
use crate::app::view::{ActionEffect, MessageView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId};

/// Action sent by an entry of a message's menu.
fn sent(view: &MessageView, action: MessageAction) -> Intent {
    match view
        .actions
        .iter()
        .find(|a| a.action == action)
        .map(|a| &a.effect)
    {
        Some(ActionEffect::Send(intent)) => intent.clone(),
        other => panic!("{action:?}: {other:?}"),
    }
}

/// Actions offered on a message, in menu order.
pub(super) fn offered(view: &MessageView) -> Vec<MessageAction> {
    view.actions.iter().map(|action| action.action).collect()
}

fn open(harness: &mut Harness, id: u64) {
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Open(message_id(id))));
}

/// Messages whose menu is open.
fn open_on(harness: &Harness) -> Vec<u64> {
    chat(harness)
        .messages
        .iter()
        .filter(|shown| shown.menu_open)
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
        offered(&shown(&harness, 201)),
        [React, Reply, Edit, CopyText, Delete]
    );
    assert_eq!(offered(&shown(&harness, 160)), [React, Reply, CopyText]);
    assert_eq!(offered(&shown(&harness, 202)), [React, Reply, CopyText]);
}

/// F34, F217: an admin pins or unpins and deletes any message, and edits
/// only their own; each entry sends the existing action.
#[test]
fn an_admin_pins_unpins_and_deletes_any_message() {
    let mut harness = opened(Role::Admin);
    created(&mut harness, pinned(202));
    created(&mut harness, message(203, ANNONCES, ME));
    let other = shown(&harness, 160);
    assert_eq!(offered(&other), [React, Reply, Pin, CopyText, Delete]);
    let effects: Vec<ActionEffect> = other.actions.iter().map(|a| a.effect.clone()).collect();
    let id = message_id(160);
    assert_eq!(
        effects,
        [
            ActionEffect::Send(Intent::React(ReactIntent::OpenForMessage(id))),
            ActionEffect::Send(Intent::Reply(ReplyIntent::Start(id))),
            ActionEffect::Send(Intent::Pins(PinIntent::Pin(id))),
            ActionEffect::Copy("message 160".into()),
            ActionEffect::Send(Intent::DeleteMessage(id)),
        ]
    );
    let labels: Vec<&str> = other.actions.iter().map(|a| a.label.as_str()).collect();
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
    let pinned = shown(&harness, 202);
    assert_eq!(offered(&pinned), [React, Reply, Unpin, CopyText, Delete]);
    assert_eq!(pinned.actions[2].label, "Désépingler");
    assert_eq!(
        pinned.actions[2].effect,
        ActionEffect::Send(Intent::Pins(PinIntent::Unpin(message_id(202))))
    );
    assert_eq!(
        offered(&shown(&harness, 203)),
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
    let own = shown(&harness, 201);
    assert_eq!(offered(&own), [Edit, CopyText, Delete]);
    assert_eq!(own.bar().count(), 1);
    assert_eq!(offered(&shown(&harness, 160)), [CopyText]);
    assert_eq!(shown(&harness, 160).bar().count(), 0);
}

/// F226: the bar shows the first actions of the menu (React, Reply,
/// Edit), the same entries in the same order.
#[test]
fn the_bar_is_the_head_of_the_menu() {
    let mut harness = opened(Role::Admin);
    created(&mut harness, message(201, ANNONCES, ME));
    let own = shown(&harness, 201);
    let bar: Vec<_> = own.bar().cloned().collect();
    assert_eq!(bar, own.actions[..3]);
    assert_eq!(
        bar.iter().map(|a| a.action).collect::<Vec<_>>(),
        [React, Reply, Edit]
    );
    let other = shown(&harness, 160);
    assert_eq!(other.bar().cloned().collect::<Vec<_>>(), other.actions[..2]);
}

/// F227: "Copier le texte" gives the text as written, formatting signs
/// and spoilers included, to every reader; the menu then closes.
#[test]
fn copy_text_gives_the_text_as_written() {
    let mut harness = opened(Role::Member);
    let written = "**gras** _penché_ ||secret|| `code` <https://exemple.fr>";
    let formatted = ChatMessage {
        body: MessageBody::new(written).unwrap(),
        ..message(201, ANNONCES, BOB)
    };
    created(&mut harness, formatted);
    let shown_message = shown(&harness, 201);
    let copy = shown_message
        .actions
        .iter()
        .find(|a| a.action == CopyText)
        .expect("Copier le texte");
    assert_eq!(copy.effect, ActionEffect::Copy(written.into()));
    open(&mut harness, 201);
    assert_eq!(open_on(&harness), [201], "a live message has its menu");
    // What the interface sends once the text is on the clipboard.
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Close));
    assert!(open_on(&harness).is_empty());
}

/// F226: one menu at a time; opening another moves it; a message that is
/// not shown opens nothing.
#[test]
fn one_menu_at_a_time() {
    let mut harness = opened(Role::Member);
    assert!(open_on(&harness).is_empty());
    open(&mut harness, 160);
    assert_eq!(open_on(&harness), [160]);
    open(&mut harness, 161);
    assert_eq!(open_on(&harness), [161]);
    open(&mut harness, 999);
    assert_eq!(open_on(&harness), [161], "unknown message");
}

/// F226: a choice closes the menu and does what it says; a click outside
/// closes it; hovering a reaction or the thread position does not.
#[test]
fn a_choice_or_a_click_outside_closes_the_menu() {
    let mut harness = opened(Role::Member);
    open(&mut harness, 160);
    let hover = ReactIntent::Pointer(
        message_id(160),
        disvoice_protocol::Emoji::new("👍").unwrap(),
        HoverSpot::Chip,
        PointerMove::Entered,
    );
    harness.intent(Intent::React(hover));
    assert_eq!(open_on(&harness), [160]);
    let reply = sent(&shown(&harness, 160), Reply);
    harness.intent(reply);
    assert!(open_on(&harness).is_empty());
    assert!(chat(&harness).composer.reply.is_some(), "band shown");
    open(&mut harness, 161);
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Close));
    assert!(open_on(&harness).is_empty());
}

/// F226, F113, F33, F211: Escape closes the menu and nothing else; the
/// mention list, the editing and the reply band close afterwards, in their
/// own order.
#[test]
fn escape_closes_the_menu_before_the_rest_of_the_chat() {
    let mut harness = opened(Role::Member);
    created(&mut harness, message(201, ANNONCES, ME));
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(160))));
    harness.intent(Intent::StartEdit(message_id(201)));
    harness.intent(Intent::Edit(Field::Composer, "@bo".into()));
    assert!(!chat(&harness).composer.suggestions.is_empty());
    open(&mut harness, 170);
    assert_eq!(open_on(&harness), [170]);
    harness.intent(Intent::Cancel);
    assert!(open_on(&harness).is_empty());
    let view = chat(&harness);
    assert!(!view.composer.suggestions.is_empty(), "list still open");
    assert!(view.composer.editing, "still editing");
    harness.intent(Intent::Cancel);
    assert!(chat(&harness).composer.suggestions.is_empty());
    assert!(chat(&harness).composer.editing);
}

/// F203, F226: the menu and the emoji picker are never open together:
/// opening the menu closes the picker, and Escape then closes the menu.
#[test]
fn the_menu_replaces_the_picker() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::React(ReactIntent::OpenForMessage(message_id(160))));
    assert!(chat(&harness).picker.is_some());
    open(&mut harness, 160);
    assert!(chat(&harness).picker.is_none());
    assert_eq!(open_on(&harness), [160]);
    harness.intent(Intent::Cancel);
    assert!(open_on(&harness).is_empty());
    let react = sent(&shown(&harness, 160), React);
    harness.intent(react);
    assert!(chat(&harness).picker.is_some(), "choosing React opens it");
}

/// F226: the menu closes when its message is deleted, and when another
/// channel is shown; it does not come back with the channel.
#[test]
fn deletion_or_another_channel_closes_the_menu() {
    let mut harness = opened(Role::Member);
    open(&mut harness, 160);
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(161),
        },
    );
    assert_eq!(open_on(&harness), [160], "another message deleted");
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    assert!(open_on(&harness).is_empty());
    open(&mut harness, 170);
    assert_eq!(open_on(&harness), [170]);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert!(open_on(&harness).is_empty());
}

/// F226, F211: with only the reply band under it, Escape closes the menu
/// and keeps the band; the next Escape cancels the band.
#[test]
fn escape_closes_the_menu_before_the_reply_band() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Reply(ReplyIntent::Start(message_id(160))));
    open(&mut harness, 170);
    assert_eq!(open_on(&harness), [170]);
    harness.intent(Intent::Cancel);
    assert!(open_on(&harness).is_empty());
    assert!(chat(&harness).composer.reply.is_some(), "band kept");
    harness.intent(Intent::Cancel);
    assert!(chat(&harness).composer.reply.is_none());
}

/// F226: showing another server closes the menu; it does not come back
/// with the first server.
#[test]
fn another_server_closes_the_menu() {
    let mut harness = opened(Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(SERVER));
    open(&mut harness, 160);
    assert_eq!(open_on(&harness), [160]);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::SelectServer(SERVER));
    assert!(open_on(&harness).is_empty());
}
