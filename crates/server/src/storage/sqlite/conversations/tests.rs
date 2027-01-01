//! Conversations on SQLite: one per pair, shown and hidden, listed by
//! activity, their unread apart from those of the channels (T117).

use disvoice_protocol::{
    ConversationKind, MessageBody, MessageId, Nickname, PublicKey, RoleId, Timestamp, UserId,
};

use super::*;
use crate::auth::login::UserWriter;
use crate::chat::{
    ChannelLookup, ConversationActivity, MessageDraft, MessageReader, MessageWriter, ReadStateStore,
};
use crate::rights::HistoryFloor;
use crate::rights::direct::Listing;

fn user(store: &mut SqliteStore, key: u8, name: &str) -> UserId {
    let nickname = Nickname::new(name).unwrap();
    let key = PublicKey::from_bytes([key; 32]);
    store.create_user(&key, &nickname, Timestamp(0)).unwrap().id
}

fn say(store: &mut SqliteStore, channel: ChannelId, author: UserId, at: i64) -> MessageId {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author,
        body: Some(MessageBody::new("bonjour").unwrap()),
        created_at: Timestamp(at),
        reply_to: None,
    };
    let id = store.insert_message(&draft).unwrap();
    store
        .record_message(channel, (Timestamp(at), author))
        .unwrap();
    id
}

fn listing(store: &SqliteStore, channel: ChannelId, user: UserId) -> Listing {
    store.seat(channel, user).unwrap().unwrap().listing
}

/// F315, F322: one conversation per pair, shown to its requester only,
/// until its first message.
#[test]
fn a_pair_has_one_conversation_shown_at_its_first_message() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let pair = Pair::of(alice, bob).unwrap();
    let place = store.open_direct(pair, alice, Timestamp(10)).unwrap();
    assert_eq!(store.open_direct(pair, bob, Timestamp(20)).unwrap(), place);
    assert_eq!(listing(&store, place, alice), Listing::Shown);
    assert_eq!(listing(&store, place, bob), Listing::Shown, "opened by bob");
    store.hide(place, bob).unwrap();
    assert_eq!(listing(&store, place, bob), Listing::Hidden);
    say(&mut store, place, bob, 30);
    assert_eq!(
        listing(&store, place, bob),
        Listing::Shown,
        "by its own too"
    );
    store.hide(place, bob).unwrap();
    say(&mut store, place, alice, 31);
    assert_eq!(listing(&store, place, bob), Listing::Shown);
    let seats = store.seats(place).unwrap();
    assert_eq!(seats.len(), 2);
    assert!(
        seats
            .iter()
            .all(|seat| seat.floor == HistoryFloor::default())
    );
}

/// F323: by decreasing activity; a hidden conversation is not listed.
#[test]
fn the_list_follows_the_activity() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let alice = user(&mut store, 1, "alice");
    let (bob, carol) = (user(&mut store, 2, "bob"), user(&mut store, 3, "carol"));
    let with_bob = store
        .open_direct(Pair::of(alice, bob).unwrap(), alice, Timestamp(1))
        .unwrap();
    let with_carol = store
        .open_direct(Pair::of(alice, carol).unwrap(), alice, Timestamp(2))
        .unwrap();
    let order = |store: &SqliteStore| -> Vec<ChannelId> {
        let rows = store
            .conversations(alice, (None, 10), true, Timestamp(0))
            .unwrap();
        rows.into_iter().map(|row| row.channel).collect()
    };
    assert_eq!(order(&store), [with_carol, with_bob]);
    say(&mut store, with_bob, bob, 5);
    assert_eq!(order(&store), [with_bob, with_carol]);
    store.hide(with_bob, alice).unwrap();
    assert_eq!(order(&store), [with_carol]);
    assert!(
        store
            .conversations(carol, (None, 10), true, Timestamp(0))
            .unwrap()
            .is_empty()
    );
}

/// F324: unread of a conversation counted for its participants only, never
/// among those of the channels; read messages are no longer counted.
#[test]
fn the_unread_of_a_conversation_stay_apart() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let place = store
        .open_direct(Pair::of(alice, bob).unwrap(), alice, Timestamp(1))
        .unwrap();
    let first = say(&mut store, place, alice, 2);
    say(&mut store, place, alice, 3);
    assert!(store.unread_counts(bob).unwrap().is_empty());
    let unread = store.conversation_unread(bob, 100, true).unwrap();
    assert_eq!(unread.len(), 1);
    assert_eq!((unread[0].channel_id, unread[0].count), (place, 2));
    assert!(
        store
            .conversation_unread(alice, 100, true)
            .unwrap()
            .is_empty()
    );
    store.set_last_read(bob, place, first).unwrap();
    assert_eq!(
        store.conversation_unread(bob, 100, true).unwrap()[0].count,
        1
    );
    let row = store
        .conversation(place, bob, Timestamp(0))
        .unwrap()
        .unwrap();
    assert_eq!(row.unread.count, 1);
    store.hide(place, bob).unwrap();
    assert!(
        store
            .conversation_unread(bob, 100, true)
            .unwrap()
            .is_empty()
    );
}

/// F330: the number of messages of a member, and those of each place the
/// configuration plan reads, leave the conversations out.
#[test]
fn message_counts_leave_conversations_out() {
    use crate::profile::MemberStats;
    use crate::provisioning::ConfigStateStore;
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let place = store
        .open_direct(Pair::of(alice, bob).unwrap(), alice, Timestamp(1))
        .unwrap();
    say(&mut store, place, alice, 2);
    assert_eq!(store.message_count(alice).unwrap().get(), 0);
    assert!(store.message_counts().unwrap().is_empty());
}

/// F320: an added member reads from the last message that exists; removed,
/// their reading leaves with them; a group deleted takes its messages and
/// unread with it, and leaves the channels of the layout alone.
#[test]
fn a_group_floors_its_new_members_and_goes_whole() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let carol = user(&mut store, 3, "carol");
    let place = store
        .insert_group(alice, &[bob], None, Timestamp(1))
        .unwrap();
    assert_eq!(store.group_count(alice).unwrap(), 1);
    assert_eq!(store.participant_count(place).unwrap(), 2);
    let head = store.head(place).unwrap().unwrap();
    assert_eq!(
        (head.kind, head.manager),
        (ConversationKind::Group, Some(alice))
    );
    let old = say(&mut store, place, alice, 2);
    store.add_member(place, carol, Timestamp(3)).unwrap();
    let seat = store.seat(place, carol).unwrap().unwrap();
    assert_eq!(seat.floor, HistoryFloor::new(old.get()));
    store.set_last_read(bob, place, old).unwrap();
    store.remove_member(place, bob).unwrap();
    assert_eq!(store.last_read(bob, place).unwrap(), None);
    store.delete_conversation(place).unwrap();
    assert!(store.head(place).unwrap().is_none());
    assert!(store.seats(place).unwrap().is_empty());
    assert!(store.message(old).unwrap().is_none());
}

/// F328: a reading is published once, when it moved past the last one
/// published; the participants read it as `seen`.
#[test]
fn a_reading_is_published_when_it_moves() {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let place = store
        .insert_group(alice, &[bob], None, Timestamp(1))
        .unwrap();
    let first = say(&mut store, place, alice, 2);
    assert!(store.publish_reads(bob, None, true).unwrap().is_empty());
    store.set_last_read(bob, place, first).unwrap();
    assert_eq!(
        store.publish_reads(bob, Some(place), true).unwrap(),
        [(place, first)]
    );
    assert!(
        store.publish_reads(bob, None, true).unwrap().is_empty(),
        "once"
    );
    let seen: Vec<Option<MessageId>> = store
        .participants(place)
        .unwrap()
        .into_iter()
        .map(|participant| participant.seen)
        .collect();
    assert!(seen.contains(&Some(first)) && seen.contains(&None));
}

/// F602: whoever shares a conversation knows its people, once it appeared to
/// them; whoever left stays known to those who read a message of theirs, and to
/// nobody who came after it.
#[test]
fn the_people_of_a_conversation_know_each_other() {
    use crate::members::TraceReader;
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let (carol, dave) = (user(&mut store, 3, "carol"), user(&mut store, 4, "dave"));
    let known_to = |store: &SqliteStore, who: UserId| {
        let traces = store.traces_of(who).unwrap();
        traces.correspondents.into_iter().collect::<Vec<_>>()
    };
    // Opened, never written to: bob has nothing of it.
    let pair = Pair::of(alice, bob).unwrap();
    let two = store.open_direct(pair, alice, Timestamp(1)).unwrap();
    assert_eq!(known_to(&store, alice), []);
    assert_eq!(known_to(&store, bob), [alice]);
    say(&mut store, two, alice, 2);
    assert_eq!(known_to(&store, alice), [bob]);

    let group = store.insert_group(carol, &[alice], None, Timestamp(3));
    let group = group.unwrap();
    assert_eq!(known_to(&store, carol), [], "no message yet");
    let last = say(&mut store, group, carol, 4);
    assert_eq!(known_to(&store, carol), [alice]);
    store.add_member(group, dave, Timestamp(5)).unwrap();
    assert_eq!(known_to(&store, carol), [alice, dave], "both take part");
    store.remove_member(group, carol).unwrap();
    assert_eq!(known_to(&store, carol), [alice], "dave reads none of it");
    let traces = store.traces_of(carol).unwrap();
    assert_eq!(traces.messages, [(group, last)]);
}

/// F319, F603: who could manage a group, by the roles of this instant.
#[test]
fn a_candidate_writes_privately_or_not() {
    use crate::rights::fixtures::MEMBER;
    let mut store = SqliteStore::open_in_memory().unwrap();
    let (alice, bob) = (user(&mut store, 1, "alice"), user(&mut store, 2, "bob"));
    let group = store.insert_group(alice, &[bob], None, Timestamp(1));
    let group = group.unwrap();
    let key = PublicKey::from_bytes([2; 32]);
    let role = RoleId::new(MEMBER).unwrap();
    store.add_holder(&key, role, Timestamp(2)).unwrap();
    let mut who: Vec<_> = store.candidates(group, Timestamp(3)).unwrap();
    who.sort_by_key(|candidate| candidate.user);
    let who: Vec<_> = who.iter().map(|one| (one.user, one.converses)).collect();
    assert_eq!(who, [(alice, false), (bob, true)]);
}
