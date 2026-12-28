//! Detached thread (F214, F35, F32): received messages, reading at the bottom of the thread,
//! pages in both directions, send, channel left, edits.

use disvoice_protocol::{
    ClientMessage, History, HistoryAnchor, MessageBody, PinnedMessages, ServerMessage,
};

use super::super::{ANNONCES, BOB, DISCUSSION, ME, channel, history_anchor, message, message_id};
use super::{
    DONE, MORE, SERVER, announces_unread, chat, detached, focused, ids, jump, marked_read, opened,
    page, scroll, scrolled,
};
use crate::app::command::Command;
use crate::app::intent::{Field, Intent};
use crate::app::thread::{Reading, ScrollReport, ScrollTo};
use crate::app::view::HistoryView;

/// F35, F214: detached thread, a received message is not added (it
/// would leave a gap), moves nothing and stays unread.
#[test]
fn a_message_received_while_detached_stays_unread_and_out_of_the_thread() {
    let mut harness = detached();
    let before = chat(&harness);
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    assert_eq!(marked_read(&commands), None);
    let view = chat(&harness);
    assert_eq!(ids(&view), ids(&before));
    assert_eq!(view.scroll, before.scroll);
    assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
}

/// F35, F214: at the latest messages but scrolled up, a received message
/// is added without being read; it is when the thread returns to the bottom.
#[test]
fn messages_are_read_only_at_the_bottom_of_the_thread() {
    let mut harness = opened();
    scrolled(&mut harness, Reading::Above);
    assert!(chat(&harness).back_to_latest);
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    assert_eq!(marked_read(&commands), None);
    assert_eq!(ids(&chat(&harness)).last(), Some(&201));
    assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
    let commands = scrolled(&mut harness, Reading::Bottom);
    assert_eq!(marked_read(&commands), Some(201));
    assert_eq!(announces_unread(&harness), None);
    assert!(!chat(&harness).back_to_latest);
    // At the bottom of a detached window, nothing is read.
    let mut harness = detached();
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    scrolled(&mut harness, Reading::Above);
    let commands = scrolled(&mut harness, Reading::Bottom);
    assert_eq!(marked_read(&commands), None);
    assert!(chat(&harness).back_to_latest);
}

/// F35, F214: thread held at the bottom of a detached window, the next page
/// that reaches the latest messages is placed on its start: nothing is
/// read until the interface has applied that scroll and said where the
/// thread is. Long page: scrolled up, nothing is read; short page, which the list
/// cannot scroll up: at the bottom, everything is read.
#[test]
fn a_newer_page_reaching_the_latest_messages_is_read_only_once_seen() {
    for (reading, read) in [(Reading::Above, None), (Reading::Bottom, Some(201))] {
        let mut harness = detached();
        scrolled(&mut harness, Reading::Above);
        scrolled(&mut harness, Reading::Bottom);
        let before = chat(&harness).scroll;
        harness.message(
            SERVER,
            ServerMessage::MessageCreated {
                message: message(201, ANNONCES, BOB),
            },
        );
        harness.intent(Intent::LoadNewer);
        let commands = harness.message(SERVER, page(ANNONCES, (152, 201), MORE, DONE));
        assert_eq!(marked_read(&commands), None);
        assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
        let view = chat(&harness);
        assert_eq!(scroll(&view), Some(ScrollTo::Message(message_id(152))));
        assert!(view.back_to_latest);
        // A report from before that scroll does not count.
        let stale = ScrollReport {
            serial: before.map_or(0, |order| order.serial),
            reading: Reading::Bottom,
        };
        let commands = harness.intent(Intent::ThreadScrolled(stale));
        assert_eq!(marked_read(&commands), None);
        let commands = scrolled(&mut harness, reading);
        assert_eq!(marked_read(&commands), read);
        assert_eq!(chat(&harness).back_to_latest, read.is_none());
    }
}

/// F32, F214: downwards, page by page, a page shorter than 50
/// reaches the latest messages; upwards, a short page reaches
/// the start of the channel (or the "since arrival" floor).
#[test]
fn short_pages_reach_both_ends() {
    let mut harness = detached();
    let commands = harness.intent(Intent::LoadNewer);
    assert_eq!(
        history_anchor(&commands),
        Some((
            channel(ANNONCES),
            HistoryAnchor::After {
                message_id: message_id(64)
            }
        ))
    );
    assert_eq!(chat(&harness).newer, HistoryView::Loading);
    assert_eq!(chat(&harness).history, HistoryView::More);
    assert!(harness.intent(Intent::LoadNewer).is_empty());
    harness.message(SERVER, page(ANNONCES, (65, 100), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(view.newer, HistoryView::Complete);
    assert_eq!(ids(&view).len(), 86);
    assert!(harness.intent(Intent::LoadNewer).is_empty());
    harness.intent(Intent::LoadOlder);
    harness.message(SERVER, page(ANNONCES, (3, 14), DONE, MORE));
    let view = chat(&harness);
    assert_eq!(view.history, HistoryView::Complete);
    assert_eq!(ids(&view).first(), Some(&3));
    assert!(harness.intent(Intent::LoadOlder).is_empty());
}

/// F214: sending a message brings back to the bottom of the thread; thread detached, the
/// latest messages are requested again, and the sent message is in them.
#[test]
fn sending_while_detached_returns_to_the_latest_messages() {
    let mut harness = detached();
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    let commands = harness.intent(Intent::SendDraft);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Request {
            message: ClientMessage::SendMessage { .. },
            ..
        }
    )));
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    let mut own = message(201, ANNONCES, ME);
    own.content = disvoice_protocol::MessageContent::text(MessageBody::new("salut").unwrap());
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: own.clone(),
        },
    );
    // The window only changes on the page's arrival, sent after the
    // message: it contains it.
    assert_eq!(ids(&chat(&harness)).first(), Some(&15));
    let ServerMessage::History(History { mut messages, .. }) =
        page(ANNONCES, (152, 200), MORE, DONE)
    else {
        unreachable!("history page");
    };
    messages.insert(0, own);
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(ANNONCES),
            messages,
            older: MORE,
            newer: DONE,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    let view = chat(&harness);
    assert_eq!(ids(&view).len(), 50);
    assert_eq!(
        view.messages.last().map(|shown| shown.body.as_str()),
        Some("salut")
    );
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(announces_unread(&harness), None);
}

/// F214: a channel left detached requests its latest messages again;
/// reopened, it is displayed on them, without highlight.
#[test]
fn a_channel_left_detached_reopens_on_its_latest_messages() {
    let mut harness = detached();
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let fetched: Vec<_> = commands
        .iter()
        .filter_map(|command| match command {
            Command::FetchHistory {
                channel, anchor, ..
            } => Some((channel.get(), *anchor)),
            _ => None,
        })
        .collect();
    assert_eq!(
        fetched,
        [
            (DISCUSSION, HistoryAnchor::Latest),
            (ANNONCES, HistoryAnchor::Latest)
        ]
    );
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    let commands = harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(history_anchor(&commands), None);
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
    assert_eq!(view.newer, HistoryView::Complete);
}

/// F214: left while a jump is awaited, the channel also requests
/// its latest messages again: the jump's page, arriving after, is ignored.
#[test]
fn a_channel_left_during_a_jump_does_not_reopen_detached() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 40);
    let commands = harness.intent(Intent::OpenHome);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    harness.intent(Intent::SelectServer(SERVER));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert_eq!(view.newer, HistoryView::Complete);
    assert!(focused(&view).is_empty());
}

/// The follow-up requested after a deleted message: before the request, the
/// bound is the new last message; after, the page is taken
/// all the same.
#[test]
fn the_next_page_after_a_deleted_message_is_kept() {
    let deleted = |id: u64| ServerMessage::MessageDeleted {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    };
    let mut harness = detached();
    harness.message(SERVER, deleted(64));
    let commands = harness.intent(Intent::LoadNewer);
    assert_eq!(
        history_anchor(&commands),
        Some((
            channel(ANNONCES),
            HistoryAnchor::After {
                message_id: message_id(63)
            }
        ))
    );
    harness.message(SERVER, page(ANNONCES, (65, 114), MORE, MORE));
    assert_eq!(ids(&chat(&harness)).last(), Some(&114));
    harness.intent(Intent::LoadNewer);
    harness.message(SERVER, deleted(114));
    harness.message(SERVER, page(ANNONCES, (115, 120), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(ids(&view).last(), Some(&120));
    assert_eq!(view.newer, HistoryView::Complete);
}

/// Message edited or deleted in a detached thread, highlight
/// included.
#[test]
fn edits_and_deletions_inside_a_detached_thread() {
    let mut harness = detached();
    let mut edited = message(40, ANNONCES, BOB);
    edited.content = disvoice_protocol::MessageContent::text(MessageBody::new("corrigé").unwrap());
    edited.edited_at = Some(disvoice_protocol::Timestamp(1));
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    let view = chat(&harness);
    let shown = view
        .messages
        .iter()
        .find(|shown| shown.id == message_id(40));
    assert!(shown.is_some_and(|shown| shown.edited && shown.body == "corrigé" && shown.focused));
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(40),
        },
    );
    let view = chat(&harness);
    assert!(focused(&view).is_empty());
    assert_eq!(ids(&view).len(), 49);
}
