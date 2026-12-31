//! Message window: awaited pages, late pages, live messages,
//! detached window (F32, F35, F214).

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryAnchor, HistoryState, MessageBody, MessageId, Nickname,
    Timestamp, UserId,
};

use super::{MessageWindow, Page, WindowPlace};

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn message(value: u64) -> ChatMessage {
    ChatMessage {
        id: id(value),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: UserId::new(2).unwrap(),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new("texte").unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: disvoice_protocol::MentionSet::none(),
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

/// Messages `from..=to`, from newest to oldest, like the server.
fn messages(from: u64, to: u64) -> Vec<ChatMessage> {
    (from..=to).rev().map(message).collect()
}

fn page(messages: &[ChatMessage], older: HistoryState, newer: HistoryState) -> Page<'_> {
    Page {
        messages,
        older,
        newer,
    }
}

fn ids(window: &MessageWindow) -> Vec<u64> {
    window.messages().map(|message| message.id.get()).collect()
}

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

fn around(value: u64) -> HistoryAnchor {
    HistoryAnchor::Around {
        message_id: id(value),
    }
}

/// Window detached on 100..=149 (page `around 125`).
fn detached() -> MessageWindow {
    let mut window = MessageWindow::default();
    window.requested(around(125));
    let loaded = messages(100, 149);
    assert!(window.received(page(&loaded, MORE, MORE)));
    window
}

#[test]
fn a_page_nobody_asked_for_is_ignored() {
    let mut window = MessageWindow::default();
    let loaded = messages(1, 3);
    assert!(!window.received(page(&loaded, DONE, DONE)));
    assert!(ids(&window).is_empty());
}

/// F214: the target message is surrounded, the thread is detached, and a
/// message received live does not enter it (it would leave a gap).
#[test]
fn a_jump_detaches_the_window_and_keeps_live_messages_out() {
    let mut window = MessageWindow::default();
    window.created(message(500));
    window.requested(around(125));
    let loaded = messages(100, 149);
    assert!(window.received(page(&loaded, MORE, MORE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    assert_eq!(
        (window.oldest(), window.newest()),
        (Some(id(100)), Some(id(149)))
    );
    assert!(!window.start_reached());
    window.created(message(501));
    assert_eq!(window.newest(), Some(id(149)));
}

/// F32: downwards, the continuation reaches the latest messages; the
/// messages received afterwards are added.
#[test]
fn loading_newer_pages_reaches_the_latest_messages() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    let next = messages(150, 199);
    assert!(window.received(page(&next, MORE, MORE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    window.requested(HistoryAnchor::After {
        message_id: id(199),
    });
    let last = messages(200, 210);
    assert!(window.received(page(&last, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    window.created(message(211));
    assert_eq!(window.newest(), Some(id(211)));
    assert_eq!(ids(&window).len(), 112);
}

/// F32: upwards, up to the start of the channel, short page included.
#[test]
fn loading_older_pages_reaches_the_start() {
    let mut window = detached();
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    let short = messages(90, 99);
    assert!(window.received(page(&short, DONE, MORE)));
    assert!(window.start_reached());
    assert_eq!(window.oldest(), Some(id(90)));
    assert_eq!(window.place(), WindowPlace::Detached);
}

/// The continuation requested after a message deleted since: the page touches
/// the new edge, it is taken.
#[test]
fn the_next_page_after_a_deleted_edge_is_taken() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    window.deleted(id(149));
    let next = messages(150, 160);
    assert!(window.received(page(&next, MORE, DONE)));
    assert_eq!(window.newest(), Some(id(160)));
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    window.deleted(id(100));
    let older = messages(80, 99);
    assert!(window.received(page(&older, MORE, MORE)));
    assert_eq!(window.oldest(), Some(id(80)));
}

/// A late page (request replaced by a jump) overwrites nothing.
#[test]
fn a_late_page_of_a_replaced_request_is_ignored() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    window.requested(around(125));
    let latest = messages(451, 500);
    assert!(!window.received(page(&latest, MORE, DONE)));
    assert!(ids(&window).is_empty());
    let target = messages(100, 149);
    assert!(window.received(page(&target, MORE, MORE)));
    // The next jump, then the page of the first, coming back afterwards.
    window.requested(around(300));
    assert!(!window.received(page(&target, MORE, MORE)));
    assert_eq!(window.oldest(), Some(id(100)));
    // An older late page does not stick to the window.
    let mut window = detached();
    window.requested(HistoryAnchor::Before {
        message_id: id(100),
    });
    let stale = messages(120, 130);
    assert!(!window.received(page(&stale, MORE, MORE)));
}

/// A late page that contains the target message forms a valid
/// window: it is taken, and the real answer then ignored.
#[test]
fn a_late_page_holding_the_target_is_a_valid_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    window.requested(around(480));
    let latest = messages(451, 500);
    assert!(window.received(page(&latest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    let answer = messages(455, 500);
    assert!(!window.received(page(&answer, MORE, DONE)));
}

/// Return to the latest messages: the detached window changes only on
/// the arrival of the page, which replaces it (a request that fails leaves it
/// as it is); the messages received afterwards are added to it.
#[test]
fn going_back_to_the_latest_replaces_a_detached_window() {
    let mut window = detached();
    window.requested(HistoryAnchor::Latest);
    assert_eq!(ids(&window).len(), 50);
    assert_eq!(window.place(), WindowPlace::Detached);
    // Received before the response: the page contains it.
    window.created(message(500));
    let latest = messages(451, 500);
    assert!(window.received(page(&latest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    assert_eq!(window.oldest(), Some(id(451)));
    window.created(message(501));
    assert_eq!(window.newest(), Some(id(501)));
    assert!(!window.start_reached());
}

/// A message received live while the window is detached, then a page "all the
/// way" read before it: the window does not reach the latest messages
/// without it, it stays detached and the continuation brings it back.
#[test]
fn a_complete_page_older_than_a_live_message_keeps_the_window_detached() {
    let mut window = detached();
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    window.created(message(170));
    let next = messages(150, 160);
    assert!(window.received(page(&next, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    window.requested(HistoryAnchor::After {
        message_id: id(160),
    });
    let rest = messages(161, 170);
    assert!(window.received(page(&rest, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
    assert_eq!(window.newest(), Some(id(170)));
    // Same thing for a jump whose page says "all the way".
    let mut window = detached();
    window.created(message(300));
    window.requested(around(120));
    let target = messages(100, 149);
    assert!(window.received(page(&target, MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Detached);
    // Deleted since, it no longer holds the window back.
    window.deleted(id(300));
    window.requested(HistoryAnchor::After {
        message_id: id(149),
    });
    assert!(window.received(page(&[], MORE, DONE)));
    assert_eq!(window.place(), WindowPlace::Latest);
}

/// Messages received live do not make a page: the window has received
/// none as long as none has arrived.
#[test]
fn live_messages_are_not_a_page() {
    let mut window = MessageWindow::default();
    window.created(message(9));
    assert!(!window.paged());
    window.requested(HistoryAnchor::Latest);
    let latest = messages(1, 9);
    assert!(window.received(page(&latest, DONE, DONE)));
    assert!(window.paged());
    assert_eq!(window.first_after(id(4)), Some(id(5)));
    assert_eq!(window.first_after(id(9)), None);
}

/// The latest messages joined to a window already at the latest messages
/// keep the older loaded pages.
#[test]
fn the_latest_page_joins_a_latest_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    let latest = messages(51, 100);
    assert!(window.received(page(&latest, MORE, DONE)));
    window.requested(HistoryAnchor::Before { message_id: id(51) });
    let older = messages(1, 50);
    assert!(window.received(page(&older, DONE, MORE)));
    window.requested(HistoryAnchor::Latest);
    let again = messages(52, 101);
    assert!(window.received(page(&again, MORE, DONE)));
    assert_eq!(ids(&window).len(), 101);
    assert!(window.start_reached());
}

/// Message edited or deleted in the window; outside it, nothing.
#[test]
fn edits_and_deletions_follow_the_window() {
    let mut window = detached();
    let mut edited = message(120);
    edited.edited_at = Some(Timestamp(9));
    window.edited(edited.clone());
    window.edited(message(600));
    assert_eq!(window.get(id(120)), Some(&edited));
    assert_eq!(window.get(id(600)), None);
    window.deleted(id(120));
    assert_eq!(window.get(id(120)), None);
    assert_eq!(ids(&window).len(), 49);
}

/// `after` only makes sense for a detached window: a page that
/// would arrive at the latest messages does not stick to it.
#[test]
fn an_after_page_needs_a_detached_window() {
    let mut window = MessageWindow::default();
    window.requested(HistoryAnchor::Latest);
    let latest = messages(1, 10);
    assert!(window.received(page(&latest, DONE, DONE)));
    window.requested(HistoryAnchor::After { message_id: id(10) });
    let next = messages(11, 12);
    assert!(!window.received(page(&next, MORE, DONE)));
}
