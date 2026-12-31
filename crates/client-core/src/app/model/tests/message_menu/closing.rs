//! One menu at a time, and what closes it (F226).

use super::{open, open_on, sent};

use crate::state::Role;
use disvoice_protocol::{ErrorCode, History, HistoryState, PinnedMessages, ServerMessage};

use super::super::call::in_call;
use super::super::pins::{DONE, SERVER, chat, opened, page};
use super::super::replies::created;
use super::super::{
    ANNONCES, BOB, DISCUSSION, Harness, ME, SALON, channel, message, message_id, user,
};
use crate::app::intent::{
    Field, HoverSpot, Intent, MessageMenuIntent, PointerMove, ReactIntent, ReplyIntent, VideoIntent,
};
use crate::app::thread::{Reading, ScrollReport};
use crate::app::video_plan::DrawnSize;
use crate::app::view::CenterView;
use crate::app::view::MessageAction::{React, Reply};
use crate::media::VideoId;
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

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
