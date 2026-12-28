//! Jump to a message and return to the latest messages (F214), history
//! in both directions (F32), unreads as long as the thread is not at the bottom
//! (F35).

mod detached;
mod follow;

use disvoice_protocol::{
    ErrorCode, History, HistoryAnchor, HistoryState, PinnedMessages, Role, ServerMessage,
};

use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, history_anchor, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::Intent;
use crate::app::thread::{Reading, ScrollReport, ScrollTo};
use crate::app::view::{ChatView, HistoryView};
use crate::servers::{RequestError, ServerId};

const SERVER: ServerId = ServerId(1);
const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn chat(harness: &Harness) -> ChatView {
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
}

/// Page of messages `from..=to` from bob, from most recent to oldest.
fn page(
    channel_id: u64,
    (from, to): (u64, u64),
    older: HistoryState,
    newer: HistoryState,
) -> ServerMessage {
    ServerMessage::History(History {
        channel_id: channel(channel_id),
        messages: (from..=to)
            .rev()
            .map(|id| message(id, channel_id, BOB))
            .collect(),
        older,
        newer,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    })
}

fn ids(view: &ChatView) -> Vec<u64> {
    view.messages.iter().map(|shown| shown.id.get()).collect()
}

fn focused(view: &ChatView) -> Vec<u64> {
    view.messages
        .iter()
        .filter(|shown| shown.focused)
        .map(|shown| shown.id.get())
        .collect()
}

fn scroll(view: &ChatView) -> Option<ScrollTo> {
    view.scroll.map(|order| order.to)
}

/// What the interface reports: the thread's place, attached to the last
/// requested scroll it applied.
fn scrolled(harness: &mut Harness, reading: Reading) -> Vec<Command> {
    let serial = chat(harness).scroll.map_or(0, |order| order.serial);
    harness.intent(Intent::ThreadScrolled(ScrollReport { serial, reading }))
}

fn jump(harness: &mut Harness, channel_id: u64, id: u64) -> Vec<Command> {
    harness.intent(Intent::JumpToMessage(channel(channel_id), message_id(id)))
}

fn around(id: u64) -> HistoryAnchor {
    HistoryAnchor::Around {
        message_id: message_id(id),
    }
}

fn marked_read(commands: &[Command]) -> Option<u64> {
    commands.iter().find_map(|command| match command {
        Command::MarkRead { message, .. } => Some(message.get()),
        _ => None,
    })
}

fn announces_unread(harness: &Harness) -> Option<String> {
    harness.server_view().groups[0].channels[0].unread.clone()
}

/// "annonces" open on its latest messages, 151 to 200.
fn opened() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    harness
}

/// "annonces" placed on message 40, surrounded by 15 to 64.
fn detached() -> Harness {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 40);
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    harness
}

/// Server refusal of a jump request.
fn refuse_jump(harness: &mut Harness, channel_id: u64, id: u64) -> Vec<Command> {
    let commands = harness.model.request_answered(
        SERVER,
        Purpose::Jump(channel(channel_id), message_id(id)),
        Err(RequestError::Rejected(ErrorCode::NotFound)),
        &harness.states,
    );
    harness.apply_local(&commands);
    commands
}

#[test]
fn a_channel_opens_at_the_bottom_without_highlight() {
    let harness = opened();
    let view = chat(&harness);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
    assert!(!view.back_to_latest);
    assert_eq!(view.newer, HistoryView::Complete);
    assert!(focused(&view).is_empty());
}

/// F214: an already loaded message, the thread scrolls to it without
/// requesting anything, and highlights it.
#[test]
fn a_jump_to_a_loaded_message_scrolls_to_it() {
    let mut harness = opened();
    let commands = jump(&mut harness, ANNONCES, 160);
    assert_eq!(history_anchor(&commands), None);
    let view = chat(&harness);
    assert_eq!(scroll(&view), Some(ScrollTo::Message(message_id(160))));
    assert_eq!(focused(&view), [160]);
    assert!(view.back_to_latest);
    assert_eq!(view.newer, HistoryView::Complete);
}

/// F214, F32: an unloaded message, those around it are requested;
/// the thread only moves on their arrival, then loads in both directions.
#[test]
fn a_jump_to_an_unloaded_message_loads_around_it() {
    let mut harness = opened();
    let commands = jump(&mut harness, ANNONCES, 40);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), around(40)))
    );
    let waiting = chat(&harness);
    assert_eq!(ids(&waiting).first(), Some(&151));
    assert!(focused(&waiting).is_empty());
    // No other page as long as the jump's is awaited.
    assert!(harness.intent(Intent::LoadOlder).is_empty());
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    let view = chat(&harness);
    assert_eq!(ids(&view), (15..=64).collect::<Vec<_>>());
    assert_eq!(focused(&view), [40]);
    assert_eq!(scroll(&view), Some(ScrollTo::Message(message_id(40))));
    assert_eq!(
        (view.history, view.newer),
        (HistoryView::More, HistoryView::More)
    );
    assert!(view.back_to_latest);
    let older = harness.intent(Intent::LoadOlder);
    assert_eq!(
        history_anchor(&older),
        Some((
            channel(ANNONCES),
            HistoryAnchor::Before {
                message_id: message_id(15)
            }
        ))
    );
}

/// F214: a refused jump (deleted message, `not_found`) leaves the thread where
/// it is, with the earlier highlight, and a short message says so.
#[test]
fn a_jump_to_a_deleted_message_leaves_the_thread_where_it_was() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 160);
    let before = chat(&harness);
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(170),
        },
    );
    let commands = jump(&mut harness, ANNONCES, 170);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), around(170)))
    );
    assert!(refuse_jump(&mut harness, ANNONCES, 170).is_empty());
    let view = chat(&harness);
    assert_eq!(focused(&view), [160]);
    assert_eq!(view.scroll, before.scroll);
    assert_eq!(ids(&view).len(), 49);
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce message n'est plus disponible.")
    );
}

/// F214, F224: a jump refused for lack of rights (channel made reserved,
/// `forbidden`) is told like a vanished message.
#[test]
fn a_jump_refused_for_rights_says_the_message_is_unavailable() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 160);
    let commands = harness.model.request_answered(
        SERVER,
        Purpose::Jump(channel(ANNONCES), message_id(160)),
        Err(RequestError::Rejected(ErrorCode::Forbidden)),
        &harness.states,
    );
    harness.apply_local(&commands);
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce message n'est plus disponible.")
    );
}

/// F214: "Back to the latest messages" requests the latest
/// messages of a detached thread again, removes the highlight, and what arrives
/// at the bottom is read.
#[test]
fn going_back_reloads_the_latest_messages() {
    let mut harness = detached();
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    let commands = harness.intent(Intent::BackToLatest);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    // The window only changes on the page's arrival.
    let waiting = chat(&harness);
    assert_eq!(ids(&waiting).first(), Some(&15));
    assert_eq!(waiting.history, HistoryView::Loading);
    assert_eq!(scroll(&waiting), Some(ScrollTo::Bottom));
    let commands = harness.message(SERVER, page(ANNONCES, (152, 201), MORE, DONE));
    assert_eq!(marked_read(&commands), Some(201));
    let view = chat(&harness);
    assert_eq!(ids(&view).last(), Some(&201));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(view.newer, HistoryView::Complete);
}

/// F214: after a jump among the loaded messages, the return requests
/// nothing, it scrolls back down.
#[test]
fn going_back_from_a_loaded_jump_only_scrolls() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 160);
    let commands = harness.intent(Intent::BackToLatest);
    assert_eq!(history_anchor(&commands), None);
    let view = chat(&harness);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
}

/// A late page (jump replaced by another, request from another
/// channel) does not overwrite the displayed thread.
#[test]
fn a_late_page_does_not_overwrite_the_thread() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 40);
    jump(&mut harness, ANNONCES, 100);
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert!(focused(&view).is_empty());
    harness.message(SERVER, page(ANNONCES, (75, 124), MORE, MORE));
    assert_eq!(focused(&chat(&harness)), [100]);
    // The "annonces" page arrives while "discussion" is displayed.
    harness.intent(Intent::LoadOlder);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.message(SERVER, page(DISCUSSION, (1, 5), DONE, DONE));
    harness.message(SERVER, page(ANNONCES, (25, 74), MORE, MORE));
    let view = chat(&harness);
    assert_eq!(ids(&view), [1, 2, 3, 4, 5]);
    assert_eq!(view.history, HistoryView::Complete);
}

/// F214: jumping to another channel opens it on the message, without
/// first requesting its latest messages nor marking it read; refused, the
/// channel receives its latest messages.
#[test]
fn a_jump_opens_another_channel() {
    let mut harness = opened();
    let commands = jump(&mut harness, DISCUSSION, 7);
    let fetched: Vec<_> = commands
        .iter()
        .filter(|command| matches!(command, Command::FetchHistory { .. }))
        .collect();
    assert_eq!(fetched.len(), 1);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(DISCUSSION), around(7)))
    );
    assert_eq!(marked_read(&commands), None);
    assert_eq!(chat(&harness).id, channel(DISCUSSION));
    let commands = refuse_jump(&mut harness, DISCUSSION, 7);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(DISCUSSION), HistoryAnchor::Latest))
    );
    let commands = harness.message(SERVER, page(DISCUSSION, (1, 5), DONE, DONE));
    assert_eq!(marked_read(&commands), Some(5));
}

/// A jump to a loaded message, while another jump awaits its
/// page, requests its own again: the first's page, late, does not replace
/// the window.
#[test]
fn a_jump_to_a_loaded_message_overrides_a_pending_jump() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 40);
    let commands = jump(&mut harness, ANNONCES, 160);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), around(160)))
    );
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    assert_eq!(ids(&chat(&harness)).first(), Some(&151));
    harness.message(SERVER, page(ANNONCES, (136, 185), MORE, MORE));
    assert_eq!(focused(&chat(&harness)), [160]);
}

/// A jump during the loading of an older page: that page
/// is ignored, and the refused jump does not leave "Loading…" displayed.
#[test]
fn a_refused_jump_does_not_leave_the_older_page_loading() {
    let mut harness = opened();
    harness.intent(Intent::LoadOlder);
    jump(&mut harness, ANNONCES, 40);
    harness.message(SERVER, page(ANNONCES, (101, 150), MORE, MORE));
    refuse_jump(&mut harness, ANNONCES, 40);
    let view = chat(&harness);
    assert_eq!(view.history, HistoryView::More);
    assert_eq!(ids(&view).first(), Some(&151));
    let older = harness.intent(Intent::LoadOlder);
    assert_eq!(
        history_anchor(&older),
        Some((
            channel(ANNONCES),
            HistoryAnchor::Before {
                message_id: message_id(151)
            }
        ))
    );
}
