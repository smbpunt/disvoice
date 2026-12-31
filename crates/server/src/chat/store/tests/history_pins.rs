//! Pinned messages named by each history page (F218): those that the reader
//! can read (F55), on the page or not, counted in its size; same scenarios in
//! memory and in SQLite.

use disvoice_protocol::{
    ErrorCode, HISTORY_PAGE_SIZE, History, HistoryAnchor, MAX_PAGE_BYTES, MAX_PINS_PER_CHANNEL,
    ServerMessage,
};

use super::*;
use crate::chat::history::{HistoryPage, history as anchored};
use crate::chat::pins::store::{pin, pins, unpin};

fn page<S: Store>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> HistoryPage {
    anchored(store, reading(viewer), channel, anchor).unwrap()
}

fn named<S: Store>(store: &S, viewer: Viewer, channel: ChannelId) -> Vec<MessageId> {
    let page = page(store, viewer, channel, HistoryAnchor::Latest);
    page.pins.as_slice().to_vec()
}

/// F218: whatever the page, it names all the pinned messages of its channel
/// and of it alone, until they are unpinned or deleted.
fn a_page_names_the_pins_it_does_not_hold<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let reader = member(alice).viewer;
    let sent: Vec<MessageId> = (0..80)
        .map(|i| post(&mut store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    let elsewhere = post(&mut store, member(alice), other, "ailleurs").id;
    assert!(named(&store, reader, channel).is_empty());
    for id in [sent[2], sent[75], elsewhere] {
        pin(&mut store, admin(bob), id).unwrap();
    }
    let expected = [sent[75], sent[2]];
    for anchor in [
        HistoryAnchor::Latest,
        HistoryAnchor::Before {
            message_id: sent[40],
        },
        HistoryAnchor::Around {
            message_id: sent[40],
        },
    ] {
        let page = page(&store, reader, channel, anchor);
        assert_eq!(page.pins.as_slice(), expected, "{anchor:?}");
    }
    assert_eq!(named(&store, reader, other), [elsewhere]);
    delete(&mut store, member(alice), sent[2]).unwrap();
    assert_eq!(named(&store, reader, channel), [sent[75]]);
    unpin(&mut store, admin(bob), sent[75]).unwrap();
    assert!(named(&store, reader, channel).is_empty());
}

/// F55: a pinned message that the reader cannot read is not named, by any
/// anchor, one of that message included: that of a channel with full history
/// is, and a reserved channel is not found.
fn an_unreadable_pin_is_not_named<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let audience = ChannelAudience::Everyone;
    let full = create_channel(&mut store, "complet", HistoryMode::Full, audience);
    let old = post(&mut store, member(alice), channel, "avant carol").id;
    let shared = post(&mut store, member(alice), full, "avant carol").id;
    let carol = create_user(&mut store, 3, "carol");
    let carol = viewer(Powers::member(), carol.history_floor);
    for id in [old, shared] {
        pin(&mut store, admin(bob), id).unwrap();
    }
    assert_eq!(named(&store, member(alice).viewer, channel), [old]);
    for anchor in [
        HistoryAnchor::Latest,
        HistoryAnchor::After { message_id: old },
        HistoryAnchor::Before { message_id: old },
    ] {
        let page = page(&store, carol, channel, anchor);
        assert!(page.pins.as_slice().is_empty(), "{anchor:?}");
    }
    assert_eq!(named(&store, carol, full), [shared]);
    let fresh = post(&mut store, member(alice), channel, "après carol").id;
    pin(&mut store, admin(bob), fresh).unwrap();
    assert_eq!(named(&store, carol, channel), [fresh]);
    let listed = pins(&store, reading(carol), channel, None).unwrap();
    assert_eq!(listed.messages.len(), 1, "as the list of the pins");
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let hidden = anchored(&store, reading(carol), reserved, HistoryAnchor::Latest);
    let hidden = hidden.map(|_| ()).map_err(ErrorCode::from);
    assert_eq!(hidden, Err(ErrorCode::NotFound));
}

/// Bytes of the frame of this page.
fn frame_bytes(channel_id: ChannelId, page: HistoryPage) -> usize {
    let frame = ServerMessage::History(History {
        channel_id,
        messages: page.messages,
        older: page.older,
        newer: page.newer,
        reactions: page.reactions,
        pins: page.pins,
    });
    serde_json::to_vec(&frame).unwrap().len()
}

/// F32, F218: the 50 pinned messages named count in the size of the page: one
/// just full keeps its 50 messages, one byte too many and the oldest is left
/// out.
fn fifty_named_pins_count_in_the_page<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let author = member(alice);
    for _ in 0..MAX_PINS_PER_CHANNEL {
        let id = post(&mut store, author, channel, "épinglé").id;
        pin(&mut store, admin(bob), id).unwrap();
    }
    let oldest = post(&mut store, author, channel, "le plus ancien").id;
    for _ in 1..HISTORY_PAGE_SIZE {
        post(&mut store, author, channel, &"e".repeat(700));
    }
    let mut with_oldest_of = |length: usize| {
        let body = MessageBody::new("e".repeat(length)).unwrap();
        let change = MessageChange::text(body);
        edit(&mut store, author, oldest, &change, Timestamp(2_000)).unwrap();
        let page = page(&store, author.viewer, channel, HistoryAnchor::Latest);
        assert_eq!(page.pins.as_slice().len(), MAX_PINS_PER_CHANNEL);
        (page.messages.len(), frame_bytes(channel, page))
    };
    let (kept, bytes) = with_oldest_of(1);
    assert_eq!(kept, HISTORY_PAGE_SIZE);
    let full = 1 + MAX_PAGE_BYTES - bytes;
    // The budget counts the states of the page at their longest.
    assert_eq!(with_oldest_of(full - 8).0, HISTORY_PAGE_SIZE);
    assert_eq!(with_oldest_of(full + 1).0, HISTORY_PAGE_SIZE - 1);
}

#[test]
fn a_page_names_the_pins_it_does_not_hold_in_memory() {
    a_page_names_the_pins_it_does_not_hold(MemoryStore::default());
}

#[test]
fn a_page_names_the_pins_it_does_not_hold_in_sqlite() {
    a_page_names_the_pins_it_does_not_hold(sqlite());
}

#[test]
fn an_unreadable_pin_is_not_named_in_memory() {
    an_unreadable_pin_is_not_named(MemoryStore::default());
}

#[test]
fn an_unreadable_pin_is_not_named_in_sqlite() {
    an_unreadable_pin_is_not_named(sqlite());
}

#[test]
fn fifty_named_pins_count_in_the_page_in_memory() {
    fifty_named_pins_count_in_the_page(MemoryStore::default());
}

#[test]
fn fifty_named_pins_count_in_the_page_in_sqlite() {
    fifty_named_pins_count_in_the_page(sqlite());
}
