//! Pinned messages (F217 to F219): limit of 50 per channel, pinning twice,
//! unpinning, deleted pinned message, rights, list filtered by the
//! floor and bounded in bytes, same scenarios in memory and in SQLite.

use disvoice_protocol::{MAX_PAGE_BYTES, MAX_PINS_PER_CHANNEL, PinState, Reply, ServerMessage};

use super::*;
use crate::chat::pins::store::{PinsPage, pin, pins, unpin};
use disvoice_protocol::ErrorCode;

fn list<S: Store>(store: &S, viewer: Viewer, channel: ChannelId) -> PinsPage {
    pins(store, reading(viewer), channel, None).unwrap()
}

fn ids(page: &PinsPage) -> Vec<MessageId> {
    page.messages.iter().map(|message| message.id).collect()
}

/// F217: the 50th pinned message passes, the 51st is refused; pinning twice
/// has no effect, even at 50; a place comes back after an unpin;
/// the pinned messages of another channel do not count.
fn fifty_pins_per_channel<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let chief = admin(bob);
    let sent: Vec<MessageId> = (0..=MAX_PINS_PER_CHANNEL)
        .map(|i| post(&mut store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    let elsewhere = post(&mut store, member(alice), other, "ailleurs").id;
    assert_eq!(pin(&mut store, chief, elsewhere).unwrap(), Some(other));
    for id in &sent[..MAX_PINS_PER_CHANNEL - 1] {
        assert_eq!(pin(&mut store, chief, *id).unwrap(), Some(channel));
    }
    let fiftieth = sent[MAX_PINS_PER_CHANNEL - 1];
    assert_eq!(pin(&mut store, chief, fiftieth).unwrap(), Some(channel));
    assert_eq!(pin(&mut store, chief, fiftieth).unwrap(), None);
    let last = sent[MAX_PINS_PER_CHANNEL];
    let refused = pin(&mut store, chief, last);
    assert!(matches!(refused, Err(ChatError::PinLimitReached)));
    assert_eq!(store.pinned_count(channel).unwrap(), MAX_PINS_PER_CHANNEL);
    assert_eq!(unpin(&mut store, chief, sent[0]).unwrap(), Some(channel));
    assert_eq!(unpin(&mut store, chief, sent[0]).unwrap(), None);
    assert_eq!(pin(&mut store, chief, last).unwrap(), Some(channel));
}

/// F217: a member can neither pin nor unpin; a message
/// unreadable for the admin is not found.
fn pinning_is_for_admins<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "à épingler").id;
    let refused = pin(&mut store, member(alice), id);
    assert!(matches!(refused, Err(ChatError::Forbidden(_))));
    pin(&mut store, admin(bob), id).unwrap();
    let refused = unpin(&mut store, member(alice), id);
    assert!(matches!(refused, Err(ChatError::Forbidden(_))));
    let late = create_user(&mut store, 3, "carol");
    let late_admin = Requester {
        user_id: late.id,
        viewer: viewer(Powers::admin(), late.history_floor),
        now: Timestamp(0),
    };
    let unknown = MessageId::new(999).unwrap();
    for target in [id, unknown] {
        let hidden = pin(&mut store, late_admin, target);
        assert!(matches!(hidden, Err(ChatError::NotFound)), "{target}");
    }
}

/// F219: a pinned message says so in the history and once edited;
/// deleted, it leaves the list and gives back its place.
fn deleted_pins_disappear<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "épinglé").id;
    pin(&mut store, admin(bob), id).unwrap();
    let (page, _) = history(&store, member(alice).viewer, channel, None).unwrap();
    assert_eq!(page[0].pin, PinState::Pinned);
    let body = MessageBody::new("épinglé, corrigé").unwrap();
    let edited = edit(
        &mut store,
        member(alice),
        id,
        &MessageChange::text(body.clone()),
        Timestamp(2_000),
    )
    .unwrap();
    assert_eq!(edited.pin, PinState::Pinned);
    assert_eq!(ids(&list(&store, member(alice).viewer, channel)), [id]);
    delete(&mut store, member(alice), id).unwrap();
    assert!(
        list(&store, member(alice).viewer, channel)
            .messages
            .is_empty()
    );
    assert_eq!(store.pinned_count(channel).unwrap(), 0);
}

/// F218: the list shows only the readable pinned messages (floor), from
/// newest to oldest, with the quoted message chosen for the reader;
/// reserved channel not found for a member.
fn the_list_follows_the_floor<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let old = post(&mut store, member(alice), channel, "avant carol").id;
    let carol = create_user(&mut store, 3, "carol");
    let carol = viewer(Powers::member(), carol.history_floor);
    let draft = MessageDraft {
        channel_id: channel,
        author_id: alice,
        body: Some(MessageBody::new("réponse").unwrap()),
        created_at: Timestamp(2_000),
        reply_to: Some(old),
    };
    let answer = send(
        &mut store,
        member(alice).viewer,
        &draft,
        &MessageFiles::Nothing,
    )
    .unwrap()
    .message
    .id;
    for id in [old, answer] {
        pin(&mut store, admin(bob), id).unwrap();
    }
    assert_eq!(
        ids(&list(&store, member(alice).viewer, channel)),
        [answer, old]
    );
    let seen = list(&store, carol, channel);
    assert_eq!(ids(&seen), [answer]);
    assert_eq!(seen.messages[0].reply, Some(Reply::Unavailable));
    assert_eq!(seen.state, HistoryState::Complete);
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let hidden = pins(&store, member(alice), reserved, None).map(|_| ());
    assert_eq!(hidden.map_err(ErrorCode::from), Err(ErrorCode::NotFound));
}

/// F218: 50 long pinned messages do not fit in a frame; each page
/// keeps the most recent (`more`), the rest starts from the oldest received, and
/// the pages put end to end return all the pinned messages.
fn the_list_is_paged_in_bytes<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let text = "é".repeat(1_500);
    let sent: Vec<MessageId> = (0..MAX_PINS_PER_CHANNEL)
        .map(|_| post(&mut store, member(alice), channel, &text).id)
        .collect();
    for id in &sent {
        pin(&mut store, admin(bob), *id).unwrap();
    }
    let reader = member(alice).viewer;
    let first = list(&store, reader, channel);
    assert_eq!(first.state, HistoryState::More);
    assert!(first.messages.len() < MAX_PINS_PER_CHANNEL);
    assert_eq!(first.messages[0].id, sent[MAX_PINS_PER_CHANNEL - 1]);
    let frame = ServerMessage::Pins {
        channel_id: channel,
        messages: first.messages.clone(),
        state: first.state,
    };
    assert!(serde_json::to_vec(&frame).unwrap().len() <= MAX_PAGE_BYTES);
    let mut all = ids(&first);
    let mut page = first;
    while page.state == HistoryState::More {
        let oldest = page.messages.last().map(|message| message.id);
        page = pins(&store, reading(reader), channel, oldest).unwrap();
        all.extend(ids(&page));
    }
    all.reverse();
    assert_eq!(all, sent);
}

#[test]
fn fifty_pins_per_channel_in_memory() {
    fifty_pins_per_channel(MemoryStore::default());
}

#[test]
fn fifty_pins_per_channel_in_sqlite() {
    fifty_pins_per_channel(sqlite());
}

#[test]
fn pinning_is_for_admins_in_memory() {
    pinning_is_for_admins(MemoryStore::default());
}

#[test]
fn pinning_is_for_admins_in_sqlite() {
    pinning_is_for_admins(sqlite());
}

#[test]
fn deleted_pins_disappear_in_memory() {
    deleted_pins_disappear(MemoryStore::default());
}

#[test]
fn deleted_pins_disappear_in_sqlite() {
    deleted_pins_disappear(sqlite());
}

#[test]
fn the_list_follows_the_floor_in_memory() {
    the_list_follows_the_floor(MemoryStore::default());
}

#[test]
fn the_list_follows_the_floor_in_sqlite() {
    the_list_follows_the_floor(sqlite());
}

#[test]
fn the_list_is_paged_in_bytes_in_memory() {
    the_list_is_paged_in_bytes(MemoryStore::default());
}

#[test]
fn the_list_is_paged_in_bytes_in_sqlite() {
    the_list_is_paged_in_bytes(sqlite());
}
