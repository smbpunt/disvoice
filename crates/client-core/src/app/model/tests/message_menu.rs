//! Actions of a message (F226, F227): the same permitted list for the
//! hover bar and the menu, by role, author, pin and connection; one menu
//! at a time, closed by a choice, Escape (before everything else of the
//! chat), a channel change or the deletion of its message; "Copy
//! text" gives the text as written.

use std::time::Duration;

use disvoice_protocol::{
    ChatMessage, ErrorCode, History, HistoryState, MessageBody, PinState, PinnedMessages, Role,
    ServerMessage,
};

use super::call::in_call;
use super::pins::{DONE, SERVER, chat, opened, page, shown};
use super::replies::created;
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, message, message_id, user};
use crate::app::intent::{
    Field, HoverSpot, Intent, MessageMenuIntent, PinIntent, PointerMove, ReactIntent, ReplyIntent,
    VideoIntent,
};
use crate::app::thread::{Reading, ScrollReport};
use crate::app::video_plan::DrawnSize;
use crate::app::view::CenterView;
use crate::app::view::MessageAction::{self, CopyText, Delete, Edit, Pin, React, Reply, Unpin};
use crate::app::view::{ActionEffect, MessageActionView};
use crate::media::VideoId;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, StopReason};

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
    let effects: Vec<ActionEffect> = other.iter().map(|a| a.effect.clone()).collect();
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
    let reply = sent(&mut harness, 160, Reply);
    open(&mut harness, 160);
    let hover = ReactIntent::Pointer(
        message_id(160),
        disvoice_protocol::Emoji::new("👍").unwrap(),
        HoverSpot::Chip,
        PointerMove::Entered,
    );
    harness.intent(Intent::React(hover));
    assert_eq!(open_on(&harness), [160]);
    // The width of a video changed: no gesture either.
    let video = VideoId::share(user(BOB));
    let drawn = VideoIntent::Drawn(video, DrawnSize::Large);
    harness.intent(Intent::Video(drawn));
    assert_eq!(open_on(&harness), [160]);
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
    let react = sent(&mut harness, 160, React);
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

/// Is the menu of message `id` of « annonces » open, chat shown or not?
fn open_in_model(harness: &Harness, id: u64) -> bool {
    harness
        .model
        .message_menu
        .is_open_on((SERVER, channel(ANNONCES)), message_id(id))
}

/// F226, F214: a jump that takes the thread away from the message closes
/// its menu; once the message is out of the loaded window, it cannot be
/// opened again.
#[test]
fn leaving_the_loaded_window_closes_the_menu() {
    let mut harness = opened(Role::Member);
    open(&mut harness, 160);
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(20)));
    assert!(!open_in_model(&harness, 160));
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(ANNONCES),
            messages: (10..=30)
                .rev()
                .map(|id| message(id, ANNONCES, BOB))
                .collect(),
            older: HistoryState::More,
            newer: HistoryState::More,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    open(&mut harness, 160);
    assert!(!open_in_model(&harness, 160), "160 is no longer loaded");
    open(&mut harness, 20);
    assert_eq!(open_on(&harness), [20]);
}

/// F226, F131: a password window raised by the server over the chat closes
/// the menu, without any action of the user.
#[test]
fn a_modal_over_the_chat_closes_the_menu() {
    let mut harness = opened(Role::Member);
    open(&mut harness, 160);
    assert!(open_in_model(&harness, 160));
    let refused = StopReason::Refused(ErrorCode::PasswordRequired);
    harness.event(
        SERVER,
        ServerEventKind::Status(ConnectionStatus::Stopped(refused)),
    );
    assert!(harness.view().modal.is_some(), "password asked");
    assert!(!open_in_model(&harness, 160));
}

/// F226, F184: going back to the call view closes the menu of the voice
/// channel's chat; it is closed when the chat comes back.
#[test]
fn the_call_view_closes_the_menu() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    harness.message(SERVER, page(SALON, (1, 3), DONE));
    open(&mut harness, 2);
    assert_eq!(open_on(&harness), [2]);
    let back = chat(&harness).call.back_to_call().expect("bouton");
    harness.intent(back);
    assert!(matches!(harness.server_view().center, CenterView::Call(_)));
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert!(open_on(&harness).is_empty());
}

/// F226, F35: the thread position reported by the interface keeps the
/// menu open; `Close` without an open menu does nothing.
#[test]
fn thread_reports_keep_the_menu_and_a_lone_close_does_nothing() {
    let mut harness = opened(Role::Member);
    open(&mut harness, 160);
    let report = ScrollReport {
        serial: 0,
        reading: Reading::Above,
    };
    harness.intent(Intent::ThreadScrolled(report));
    assert_eq!(open_on(&harness), [160]);
    harness.intent(Intent::Cancel);
    let before = harness.view();
    let commands = harness.intent(Intent::MessageMenu(MessageMenuIntent::Close));
    assert!(commands.is_empty());
    assert_eq!(harness.view(), before);
}
