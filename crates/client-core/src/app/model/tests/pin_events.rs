//! Pinned messages under server events (F218, F219): the list follows
//! pins, unpins, deletions and edits, out of order too; the
//! thread's pin line; the list requested again
//! when what the reader can read changes.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    ChatMessage, History, HistoryMode, MessageBody, PinnedMessages, ServerMessage, Timestamp,
};

use super::pins::{
    DONE, MORE, SERVER, chat, items, listed, opened, page, pinned, pins, pins_request, shown,
    toggle,
};
use super::{ANNONCES, BOB, DISCUSSION, channel, message, message_id};
use crate::app::intent::Intent;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

fn pin(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessagePinned {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn unpin(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessageUnpinned {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn deleted(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessageDeleted {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn edited(message: ChatMessage, body: &str) -> ServerMessage {
    ServerMessage::MessageEdited {
        message: ChatMessage {
            content: disvoice_protocol::MessageContent::text(MessageBody::new(body).unwrap()),
            edited_at: Some(Timestamp(1_795_784_800_000)),
            ..message
        },
    }
}

/// Text of the excerpt of the list's first pinned message.
fn first_excerpt(harness: &super::Harness) -> String {
    items(harness)[0]
        .excerpt
        .iter()
        .map(|part| part.text.as_str())
        .collect()
}

/// F218, F219: `message_pinned` of a loaded message adds it at the head of
/// the list and marks it in the thread; of an unloaded message, the list
/// is requested again.
#[test]
fn the_list_follows_message_pinned() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[120], DONE));
    assert!(pins_request(&harness.message(SERVER, pin(160, ANNONCES))).is_none());
    assert_eq!(listed(&harness), [160, 120]);
    assert!(shown(&harness, 160).pin.pinned);
    let commands = harness.message(SERVER, pin(130, ANNONCES));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    // A second announcement before the response does not request another.
    assert!(pins_request(&harness.message(SERVER, pin(140, ANNONCES))).is_none());
    harness.message(SERVER, pins(ANNONCES, &[160, 140, 130, 120], DONE));
    assert_eq!(listed(&harness), [160, 140, 130, 120]);
}

/// F218: unpinned, it leaves the list and loses its mark.
#[test]
fn the_list_follows_message_unpinned() {
    let mut harness = opened(Role::Member);
    harness.message(SERVER, pin(160, ANNONCES));
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    harness.message(SERVER, unpin(160, ANNONCES));
    assert_eq!(listed(&harness), [120]);
    assert!(!shown(&harness, 160).pin.pinned);
}

/// F218: deleted, it leaves the list; announced pinned after its
/// deletion (out of order), it does not come back.
#[test]
fn the_list_follows_message_deleted() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    harness.message(SERVER, deleted(160, ANNONCES));
    assert_eq!(listed(&harness), [120]);
    harness.message(SERVER, deleted(170, ANNONCES));
    let commands = harness.message(SERVER, pin(170, ANNONCES));
    assert!(pins_request(&commands).is_none());
    assert_eq!(listed(&harness), [120]);
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F218: edited, its excerpt follows, whether it is loaded in the thread or not.
#[test]
fn the_list_follows_message_edited() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 40], DONE));
    harness.message(SERVER, edited(pinned(160, ANNONCES), "corrigé ||fin||"));
    assert_eq!(first_excerpt(&harness), "corrigé xxx", "spoiler hidden");
    assert!(shown(&harness, 160).pin.pinned);
    harness.message(SERVER, edited(pinned(40, ANNONCES), "ancien corrigé"));
    let old: String = items(&harness)[1]
        .excerpt
        .iter()
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(old, "ancien corrigé");
}

/// Unreads of "discussion" and "annonces".
fn unread_counts(harness: &super::Harness) -> (u64, u64) {
    let state = &harness.states.servers[&SERVER];
    (
        state.unread(channel(DISCUSSION)),
        state.unread(channel(ANNONCES)),
    )
}

/// F219: "A message was pinned." under the most recent of the thread; neither
/// unread nor channel message, it disappears when the thread reloads.
#[test]
fn the_pin_notice_is_not_a_message() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.message(SERVER, page(DISCUSSION, (1, 5), DONE));
    let unread = unread_counts(&harness);
    harness.message(SERVER, pin(3, DISCUSSION));
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    // The line does not count as unread in its channel.
    assert_eq!(unread_counts(&harness), unread);
    assert_eq!(chat(&harness).messages.len(), 5);
    let state = &harness.states.servers[&SERVER];
    assert_eq!(state.messages(channel(DISCUSSION)).len(), 5);
    // A message from bob arrives: the line stays where it was.
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(6, DISCUSSION, BOB),
        },
    );
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    assert_eq!(shown(&harness, 6).pin.notices, 0);
    // Une annonce ailleurs non plus.
    let unread = unread_counts(&harness);
    harness.message(SERVER, pin(160, ANNONCES));
    assert_eq!(unread_counts(&harness), unread);
    // A deletion in another channel leaves the line.
    harness.message(SERVER, deleted(160, ANNONCES));
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    // Reloaded (refreshed view), the thread no longer has the line.
    let snapshot = super::welcome("Un", Role::Member).server;
    harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    harness.message(SERVER, page(DISCUSSION, (1, 6), DONE));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F214, F219: thread detached after a jump, no line; the pin of the
/// loaded messages follows all the same.
#[test]
fn a_detached_thread_gets_no_notice() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(40)));
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(ANNONCES),
            messages: (30..=50)
                .rev()
                .map(|id| message(id, ANNONCES, BOB))
                .collect(),
            older: MORE,
            newer: MORE,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        }),
    );
    harness.message(SERVER, pin(40, ANNONCES));
    harness.message(SERVER, pin(190, ANNONCES));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    assert!(shown(&harness, 40).pin.pinned);
}

/// F55, F218: the open list is requested again on the refreshed view, on
/// the change of the channel's history setting and on reconnection; a
/// late page from before the cut is ignored.
#[test]
fn the_list_is_asked_again_when_access_changes() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let snapshot = super::welcome("Un", Role::Member).server;
    let commands = harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    // Same layout: nothing; history setting changed: requested again.
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    let layout = |channels| ServerMessage::LayoutChanged {
        categories: categories.clone(),
        channels,
    };
    assert!(pins_request(&harness.message(SERVER, layout(channels.clone()))).is_none());
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.history = HistoryMode::Full;
        }
    }
    let commands = harness.message(SERVER, layout(channels));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    // Cut: the awaited page will not arrive, a late page is
    // ignored; resynchronized, the list is requested again.
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    harness.message(SERVER, pins(ANNONCES, &[190], DONE));
    assert_eq!(listed(&harness), [160]);
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 160], DONE));
    assert_eq!(listed(&harness), [190, 160]);
}

/// A pin in another channel touches neither the open list nor the
/// displayed thread.
#[test]
fn another_channel_pin_leaves_the_list_alone() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let commands = harness.message(SERVER, pin(4, DISCUSSION));
    assert!(pins_request(&commands).is_none());
    harness.message(SERVER, unpin(160, DISCUSSION));
    assert_eq!(listed(&harness), [160]);
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    assert!(!shown(&harness, 160).pin.pinned);
}

/// F218: a pin or unpin announced before the first page
/// requests it again on its arrival, because it may have been read before it; the
/// requested page is authoritative.
#[test]
fn a_pin_change_before_the_first_page_asks_again() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let commands = harness.message(SERVER, unpin(120, ANNONCES));
    assert!(pins_request(&commands).is_none());
    let commands = harness.message(SERVER, pin(160, ANNONCES));
    assert!(pins_request(&commands).is_none());
    let commands = harness.message(SERVER, pins(ANNONCES, &[120], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    assert_eq!(listed(&harness), [160]);
}

/// F218: reconnection in the real order, `Welcome` (synchronized) then
/// `Connected`: the list requested again on synchronization is not
/// forgotten at `Connected`, its page is displayed.
#[test]
fn the_list_asked_at_synchronization_survives_connected() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    harness.message(SERVER, pins(ANNONCES, &[190, 160], DONE));
    assert_eq!(listed(&harness), [190, 160]);
}
