//! "Since arrival" history, unread counts with the floor and channel
//! reserved to admins: same scenarios in memory and in SQLite.

use disvoice_protocol::ErrorCode;

use super::*;

/// Alice (member) posts `before` messages in the channel, then carol arrives.
fn newcomer_after<S: Setup>(
    store: &mut S,
    channel: ChannelId,
    alice: UserId,
    before: usize,
) -> (Vec<MessageId>, UserRecord) {
    let old = (0..before)
        .map(|i| post(store, member(alice), channel, &format!("avant {i}")).id)
        .collect();
    (old, create_user(store, 3, "carol"))
}

fn as_member(user: &UserRecord) -> Requester {
    Requester {
        user_id: user.id,
        viewer: viewer(Powers::member(), user.history_floor),
        now: Timestamp(0),
    }
}

fn ids(messages: &[ChatMessage]) -> Vec<MessageId> {
    messages.iter().map(|message| message.id).collect()
}

fn not_found(error: ChatError) -> bool {
    ErrorCode::from(error) == ErrorCode::NotFound
}

fn since_join_pages_stop_at_the_floor<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let (old, carol) = newcomer_after(&mut store, channel, alice, 60);
    assert_eq!(carol.history_floor, HistoryFloor::new(old[59].get()));
    let recent: Vec<MessageId> = (0..55)
        .map(|i| post(&mut store, member(alice), channel, &format!("après {i}")).id)
        .collect();
    let reader = as_member(&carol).viewer;
    let (first, state) = history(&store, reader, channel, None).unwrap();
    assert_eq!((first.len(), state), (50, HistoryState::More));
    let (second, state) = history(&store, reader, channel, Some(first[49].id)).unwrap();
    assert_eq!(
        (ids(&second), state),
        (
            recent[..5].iter().rev().copied().collect(),
            HistoryState::Complete
        )
    );
    // A page requested under the floor is empty.
    let (below, state) = history(&store, reader, channel, Some(old[10])).unwrap();
    assert_eq!((below.len(), state), (0, HistoryState::Complete));
}

fn full_history_shows_everything<S: Setup>(mut store: S) {
    let (alice, _, _, _) = prepare(&mut store);
    let full = create_channel(
        &mut store,
        "complet",
        HistoryMode::Full,
        ChannelAudience::Everyone,
    );
    let (old, carol) = newcomer_after(&mut store, full, alice, 3);
    let (page, state) = history(&store, as_member(&carol).viewer, full, None).unwrap();
    assert_eq!(state, HistoryState::Complete);
    assert_eq!(ids(&page), old.iter().rev().copied().collect::<Vec<_>>());
    // The old message is readable: carol can mark it as read.
    mark_read(&mut store, as_member(&carol), full, old[2]).unwrap();
}

fn old_messages_do_not_exist_for_the_newcomer<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let (old, carol) = newcomer_after(&mut store, channel, alice, 2);
    let body = MessageBody::new("non").unwrap();
    promote(&mut store, 3);
    let carol_admin = Requester {
        user_id: carol.id,
        viewer: viewer(Powers::admin(), carol.history_floor),
        now: Timestamp(0),
    };
    let edit_error = edit(
        &mut store,
        carol_admin,
        old[0],
        &MessageChange::text(body.clone()),
        Timestamp(5),
    )
    .unwrap_err();
    assert!(not_found(edit_error));
    assert!(not_found(
        delete(&mut store, carol_admin, old[0]).unwrap_err()
    ));
    let read_error = mark_read(&mut store, as_member(&carol), channel, old[1]).unwrap_err();
    assert!(not_found(read_error));
    // Alice, who arrived before, keeps control of her messages.
    delete(&mut store, member(alice), old[0]).unwrap();
}

fn unread_never_counts_messages_before_arrival<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let full = create_channel(
        &mut store,
        "complet",
        HistoryMode::Full,
        ChannelAudience::Everyone,
    );
    post(&mut store, member(alice), full, "ancien");
    let (_, carol) = newcomer_after(&mut store, channel, alice, 4);
    assert_eq!(
        store.unread_counts(carol.id, carol.history_floor).unwrap(),
        []
    );
    post(&mut store, member(alice), full, "nouveau");
    let count = |channel_id, count| UnreadCount {
        channel_id,
        count,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    };
    assert_eq!(
        store.unread_counts(carol.id, carol.history_floor).unwrap(),
        [count(full, 1)]
    );
}

fn reserved_channel_does_not_exist_for_members<S: Setup>(mut store: S) {
    let (alice, bob, _, _) = prepare(&mut store);
    let reserved = create_channel(
        &mut store,
        "admins",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let sent = post(&mut store, admin(alice), reserved, "entre admins");
    let draft = MessageDraft {
        channel_id: reserved,
        author_id: bob,
        body: Some(MessageBody::new("coucou").unwrap()),
        created_at: Timestamp(0),
        reply_to: None,
    };
    let reader = member(bob);
    assert!(not_found(
        send(&mut store, reader.viewer, &draft, &MessageFiles::Nothing).unwrap_err()
    ));
    assert!(not_found(
        history(&store, reader.viewer, reserved, None).unwrap_err()
    ));
    assert!(not_found(
        mark_read(&mut store, reader, reserved, sent.id).unwrap_err()
    ));
    assert!(not_found(delete(&mut store, reader, sent.id).unwrap_err()));
    let body = MessageBody::new("non").unwrap();
    assert!(not_found(
        edit(
            &mut store,
            reader,
            sent.id,
            &MessageChange::text(body.clone()),
            Timestamp(1)
        )
        .unwrap_err()
    ));
    let (page, _) = history(&store, admin(bob).viewer, reserved, None).unwrap();
    assert_eq!(ids(&page), [sent.id]);
}

#[test]
fn since_join_pages_stop_at_the_floor_in_memory() {
    since_join_pages_stop_at_the_floor(MemoryStore::default());
}

#[test]
fn since_join_pages_stop_at_the_floor_in_sqlite() {
    since_join_pages_stop_at_the_floor(sqlite());
}

#[test]
fn full_history_shows_everything_in_memory() {
    full_history_shows_everything(MemoryStore::default());
}

#[test]
fn full_history_shows_everything_in_sqlite() {
    full_history_shows_everything(sqlite());
}

#[test]
fn old_messages_do_not_exist_for_the_newcomer_in_memory() {
    old_messages_do_not_exist_for_the_newcomer(MemoryStore::default());
}

#[test]
fn old_messages_do_not_exist_for_the_newcomer_in_sqlite() {
    old_messages_do_not_exist_for_the_newcomer(sqlite());
}

#[test]
fn unread_never_counts_messages_before_arrival_in_memory() {
    unread_never_counts_messages_before_arrival(MemoryStore::default());
}

#[test]
fn unread_never_counts_messages_before_arrival_in_sqlite() {
    unread_never_counts_messages_before_arrival(sqlite());
}

#[test]
fn reserved_channel_does_not_exist_for_members_in_memory() {
    reserved_channel_does_not_exist_for_members(MemoryStore::default());
}

#[test]
fn reserved_channel_does_not_exist_for_members_in_sqlite() {
    reserved_channel_does_not_exist_for_members(sqlite());
}
