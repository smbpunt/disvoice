//! Anchored history (F214) and pages bounded in bytes (F32): same
//! scenarios in memory and in SQLite.

use disvoice_protocol::{
    ErrorCode, History, HistoryAnchor, MAX_FRAME_BYTES, MAX_PAGE_BYTES, PinnedMessages,
    ServerMessage,
};

use super::*;
use crate::chat::history::{HistoryPage, history as anchored};

fn page<S: Store>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> HistoryPage {
    anchored(store, reading(viewer), channel, anchor).unwrap()
}

/// Identifiers of the page, from oldest to newest.
fn ascending(page: &HistoryPage) -> Vec<MessageId> {
    page.messages
        .iter()
        .rev()
        .map(|message| message.id)
        .collect()
}

fn states(page: &HistoryPage) -> (HistoryState, HistoryState) {
    (page.older, page.newer)
}

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

/// Identifiers (from oldest to newest) and states of a page.
type Seen = (Vec<MessageId>, (HistoryState, HistoryState));

/// 120 messages posted by alice: their identifiers, the channel, its view.
fn hundred_twenty<S: Setup>(store: &mut S) -> (Vec<MessageId>, ChannelId, Viewer) {
    let (alice, _, channel, _) = prepare(store);
    let sent = (0..120)
        .map(|i| post(store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    (sent, channel, member(alice).viewer)
}

fn seen<S: Store>(store: &S, viewer: Viewer, channel: ChannelId, anchor: HistoryAnchor) -> Seen {
    let page = page(store, viewer, channel, anchor);
    (ascending(&page), states(&page))
}

fn before_and_after_give_both_sides<S: Setup>(mut store: S) {
    let (sent, channel, reader) = hundred_twenty(&mut store);
    let at = |anchor| seen(&store, reader, channel, anchor);
    let before = |id: MessageId| HistoryAnchor::Before { message_id: id };
    let after = |id: MessageId| HistoryAnchor::After { message_id: id };
    let latest = at(HistoryAnchor::Latest);
    assert_eq!(latest, (sent[70..].to_vec(), (MORE, DONE)));
    assert_eq!(at(before(sent[60])), (sent[10..60].to_vec(), (MORE, MORE)));
    assert_eq!(at(before(sent[30])), (sent[..30].to_vec(), (DONE, MORE)));
    // `after` returns those that follow immediately, not the most recent.
    assert_eq!(at(after(sent[9])), (sent[10..60].to_vec(), (MORE, MORE)));
    assert_eq!(at(after(sent[80])), (sent[81..].to_vec(), (MORE, DONE)));
}

fn around_keeps_twenty_five_before_and_twenty_four_after<S: Setup>(mut store: S) {
    let (sent, channel, reader) = hundred_twenty(&mut store);
    let around = |id: MessageId| {
        let anchor = HistoryAnchor::Around { message_id: id };
        seen(&store, reader, channel, anchor)
    };
    assert_eq!(around(sent[60]), (sent[35..85].to_vec(), (MORE, MORE)));
    // Near an edge, the page is completed from the other side.
    assert_eq!(around(sent[3]), (sent[..28].to_vec(), (DONE, MORE)));
    assert_eq!(around(sent[110]), (sent[85..].to_vec(), (MORE, DONE)));
}

fn around_needs_a_readable_message_of_the_channel<S: Setup>(mut store: S) {
    let (alice, _, channel, other) = prepare(&mut store);
    let elsewhere = post(&mut store, member(alice), other, "ailleurs").id;
    let gone = post(&mut store, member(alice), channel, "supprimé").id;
    delete(&mut store, member(alice), gone).unwrap();
    let old = post(&mut store, member(alice), channel, "ancien").id;
    let carol = create_user(&mut store, 3, "carol");
    let newcomer = viewer(Powers::member(), carol.history_floor);
    let unknown = MessageId::new(999).unwrap();
    for (reader, target) in [
        (member(alice).viewer, unknown),
        (member(alice).viewer, gone),
        (member(alice).viewer, elsewhere),
        // Under the floor in "since arrival".
        (newcomer, old),
    ] {
        let found = anchored(
            &store,
            reading(reader),
            channel,
            HistoryAnchor::Around { message_id: target },
        );
        assert!(matches!(found, Err(ChatError::NotFound)), "{target}");
    }
}

/// `around` by a member on a message of a reserved channel: same answer
/// as for a message that does not exist, through the reserved channel as through a
/// public channel.
fn around_does_not_reveal_a_reserved_message<S: Setup>(mut store: S) {
    let (alice, bob, public, _) = prepare(&mut store);
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let secret = post(&mut store, admin(bob), reserved, "secret").id;
    let reader = member(alice).viewer;
    let around = |channel, message_id| {
        anchored(
            &store,
            reading(reader),
            channel,
            HistoryAnchor::Around { message_id },
        )
        .map_err(ErrorCode::from)
    };
    let unknown = around(public, MessageId::new(999).unwrap());
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    assert_eq!(around(public, secret), unknown);
    assert_eq!(around(reserved, secret), unknown);
}

/// Under the floor of a "since arrival" channel, `before` and `after`
/// return the same page whether the bound exists or not: nothing betrays the
/// messages from before the arrival.
fn bounds_under_the_floor_reveal_nothing<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let old: Vec<MessageId> = (0..4)
        .map(|i| post(&mut store, member(alice), channel, &format!("avant {i}")).id)
        .collect();
    delete(&mut store, member(alice), old[2]).unwrap();
    let carol = create_user(&mut store, 3, "carol");
    let recent: Vec<MessageId> = (0..3)
        .map(|i| post(&mut store, member(alice), channel, &format!("après {i}")).id)
        .collect();
    let reader = viewer(Powers::member(), carol.history_floor);
    let at = |anchor| seen(&store, reader, channel, anchor);
    let (existing, gone) = (old[1], old[2]);
    let before = |message_id| HistoryAnchor::Before { message_id };
    let after = |message_id| HistoryAnchor::After { message_id };
    assert_eq!(at(before(existing)), (Vec::new(), (DONE, MORE)));
    assert_eq!(at(before(existing)), at(before(gone)));
    assert_eq!(at(after(existing)), (recent.clone(), (DONE, DONE)));
    assert_eq!(at(after(existing)), at(after(gone)));
}

/// `before` and `after` are only bounds: a message deleted between
/// two pages does not block the rest.
fn bounds_may_be_deleted<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let sent: Vec<MessageId> = (0..5)
        .map(|i| post(&mut store, member(alice), channel, &format!("m{i}")).id)
        .collect();
    delete(&mut store, member(alice), sent[2]).unwrap();
    let reader = member(alice).viewer;
    let after = page(
        &store,
        reader,
        channel,
        HistoryAnchor::After {
            message_id: sent[2],
        },
    );
    assert_eq!(ascending(&after), sent[3..]);
    assert_eq!(states(&after), (MORE, DONE));
    let before = page(
        &store,
        reader,
        channel,
        HistoryAnchor::Before {
            message_id: sent[2],
        },
    );
    assert_eq!(ascending(&before), sent[..2]);
    assert_eq!(states(&before), (DONE, MORE));
}

/// 50 messages of 2,000 characters of 4 bytes: the page fits in one
/// frame, cut on the old side; `around` keeps the targeted message.
fn pages_are_bounded_in_bytes<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let long = "😀".repeat(disvoice_protocol::MAX_MESSAGE_CHARS);
    let sent: Vec<MessageId> = (0..60)
        .map(|_| post(&mut store, member(alice), channel, &long).id)
        .collect();
    let reader = member(alice).viewer;
    let frame = |page: &HistoryPage| {
        let message = ServerMessage::History(History {
            channel_id: channel,
            messages: page.messages.clone(),
            older: page.older,
            newer: page.newer,
            reactions: Vec::new(),
            pins: PinnedMessages::default(),
        });
        serde_json::to_vec(&message).unwrap().len()
    };
    let latest = page(&store, reader, channel, HistoryAnchor::Latest);
    let kept = latest.messages.len();
    assert!(kept > 1 && kept < 10, "{kept} messages");
    assert!(frame(&latest) <= MAX_PAGE_BYTES && MAX_PAGE_BYTES < MAX_FRAME_BYTES);
    assert_eq!(ascending(&latest), sent[60 - kept..]);
    assert_eq!(states(&latest), (MORE, DONE));
    let after = page(
        &store,
        reader,
        channel,
        HistoryAnchor::After {
            message_id: sent[0],
        },
    );
    assert_eq!(ascending(&after), sent[1..=kept]);
    assert_eq!(states(&after), (MORE, MORE));
    let around = page(
        &store,
        reader,
        channel,
        HistoryAnchor::Around {
            message_id: sent[30],
        },
    );
    let ids = ascending(&around);
    assert!(ids.contains(&sent[30]) && frame(&around) <= MAX_PAGE_BYTES);
    // Cut on both sides, one place short around the targeted message.
    let position = ids.iter().position(|id| *id == sent[30]).unwrap();
    assert!(position.abs_diff(ids.len() - 1 - position) <= 1, "{ids:?}");
    assert_eq!(states(&around), (MORE, MORE));
}

#[test]
fn before_and_after_give_both_sides_in_memory() {
    before_and_after_give_both_sides(MemoryStore::default());
}

#[test]
fn before_and_after_give_both_sides_in_sqlite() {
    before_and_after_give_both_sides(sqlite());
}

#[test]
fn around_keeps_twenty_five_before_and_twenty_four_after_in_memory() {
    around_keeps_twenty_five_before_and_twenty_four_after(MemoryStore::default());
}

#[test]
fn around_keeps_twenty_five_before_and_twenty_four_after_in_sqlite() {
    around_keeps_twenty_five_before_and_twenty_four_after(sqlite());
}

#[test]
fn around_needs_a_readable_message_of_the_channel_in_memory() {
    around_needs_a_readable_message_of_the_channel(MemoryStore::default());
}

#[test]
fn around_needs_a_readable_message_of_the_channel_in_sqlite() {
    around_needs_a_readable_message_of_the_channel(sqlite());
}

#[test]
fn around_does_not_reveal_a_reserved_message_in_memory() {
    around_does_not_reveal_a_reserved_message(MemoryStore::default());
}

#[test]
fn around_does_not_reveal_a_reserved_message_in_sqlite() {
    around_does_not_reveal_a_reserved_message(sqlite());
}

#[test]
fn bounds_under_the_floor_reveal_nothing_in_memory() {
    bounds_under_the_floor_reveal_nothing(MemoryStore::default());
}

#[test]
fn bounds_under_the_floor_reveal_nothing_in_sqlite() {
    bounds_under_the_floor_reveal_nothing(sqlite());
}

#[test]
fn bounds_may_be_deleted_in_memory() {
    bounds_may_be_deleted(MemoryStore::default());
}

#[test]
fn bounds_may_be_deleted_in_sqlite() {
    bounds_may_be_deleted(sqlite());
}

#[test]
fn pages_are_bounded_in_bytes_in_memory() {
    pages_are_bounded_in_bytes(MemoryStore::default());
}

#[test]
fn pages_are_bounded_in_bytes_in_sqlite() {
    pages_are_bounded_in_bytes(sqlite());
}
