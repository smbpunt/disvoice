//! Mentions stored with their message, recomputed on modification
//! and counted in the unread counts: same scenarios in memory and in SQLite
//! (F112, F114, F116).

use disvoice_protocol::{MentionedUsers, MessageContent};

use super::*;
use crate::moderation::AdminKeys;
use crate::rights::fixtures::{Rank, powers};

fn users(ids: &[UserId]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.to_vec()).unwrap(),
    }
}

/// Unread counts of a channel: (messages, `@pseudo` mentions, `@tous` mentions).
fn unread(store: &impl ReadStateStore, user: UserId, channel: ChannelId) -> (u64, u64, u64) {
    store
        .unread_counts(user)
        .unwrap()
        .into_iter()
        .find(|count| count.channel_id == channel)
        .map_or((0, 0, 0), |count| {
            (count.count, count.mentions, count.everyone_mentions)
        })
}

/// The mention is returned with the message, counted apart from unread counts, and
/// recomputed when the message changes; the author does not mention themselves.
fn mentions_are_stored_counted_and_recomputed<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let sent = post(&mut store, member(alice), channel, "@bob @alice on y va ?");
    assert_eq!(sent.mentions, users(&[bob]));
    post(&mut store, member(alice), channel, "sans mention");
    assert_eq!(unread(&store, bob, channel), (2, 1, 0));
    let (page, _) = history(&store, member(bob), channel, None).unwrap();
    assert_eq!(page[1].mentions, users(&[bob]));
    let body = MessageBody::new("finalement non").unwrap();
    let edited = edit(
        &mut store,
        member(alice),
        sent.id,
        &MessageChange::text(body.clone()),
        Timestamp(5),
    )
    .unwrap();
    assert_eq!(edited.mentions, MentionSet::none());
    assert_eq!(unread(&store, bob, channel), (2, 0, 0));
    let body = MessageBody::new("@BOB finalement oui").unwrap();
    let edited = edit(
        &mut store,
        member(alice),
        sent.id,
        &MessageChange::text(body.clone()),
        Timestamp(6),
    )
    .unwrap();
    assert_eq!(edited.mentions, users(&[bob]));
    mark_read(&mut store, member(bob), channel, edited.id).unwrap();
    assert_eq!(unread(&store, bob, channel), (1, 0, 0));
}

/// F114, F152: `@tous` from an admin counts for each reader, apart from the
/// `@nickname` mentions; from a member, it is only text.
fn everyone_is_reserved_to_admins<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let plain = post(&mut store, member(alice), channel, "@tous ce soir ?");
    assert_eq!(plain.mentions, MentionSet::none());
    let loud = post(&mut store, admin(alice), channel, "@tous ce soir !");
    assert_eq!(loud.mentions, MentionSet::Everyone);
    assert_eq!(unread(&store, bob, channel), (2, 0, 1));
    let (page, _) = history(&store, member(bob), channel, None).unwrap();
    assert_eq!(page[0].mentions, MentionSet::Everyone);
    post(&mut store, member(alice), channel, "@bob à toi");
    assert_eq!(unread(&store, bob, channel), (3, 1, 1));
}

/// F116: a member is not mentioned in a reserved channel; a
/// newcomer is not mentioned by the edit of a message predating
/// their arrival in "since arrival".
fn only_readers_are_mentioned<S: Setup + AdminKeys>(mut store: S) {
    let (alice, bob, public, _) = prepare(&mut store);
    let dave = create_user(&mut store, 4, "dave");
    store
        .add_admin_key(&PublicKey::from_bytes([4; 32]), Timestamp(0))
        .unwrap();
    let reserved = create_channel(&mut store, "admins", HistoryMode::Full, reserved());
    let sent = post(&mut store, admin(alice), reserved, "@bob @dave réunion");
    assert_eq!(sent.mentions, users(&[dave.id]));
    let old = post(&mut store, member(alice), public, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let body = MessageBody::new("@carol tu vois ça ?").unwrap();
    let edited = edit(
        &mut store,
        member(alice),
        old.id,
        &MessageChange::text(body.clone()),
        Timestamp(9),
    )
    .unwrap();
    assert_eq!(edited.mentions, MentionSet::none());
    let recent = post(&mut store, member(bob), public, "@carol et maintenant ?");
    assert_eq!(recent.mentions, users(&[carol.id]));
}

/// F112, X206: whoever does not see the members designates only those they
/// know: an admin, an author they read, someone they see in voice. The name of
/// the others stays text, as a name that nobody has; an edit follows the same
/// rule.
fn a_visitor_designates_only_whom_they_know<S: Setup + AdminKeys>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let carol = create_user(&mut store, 3, "carol");
    let dave = create_user(&mut store, 4, "dave");
    store
        .add_admin_key(&PublicKey::from_bytes([4; 32]), Timestamp(0))
        .unwrap();
    post(&mut store, member(bob), channel, "bonjour");
    let visitor = Requester {
        viewer: Viewer::new(powers(Rank::Visitor)),
        ..member(alice)
    };
    let text = "@bob @carol @dave @personne";
    let sent = post(&mut store, visitor, channel, text);
    assert_eq!(sent.mentions, users(&[bob, dave.id]));
    let MessageContent::Text(content) = &sent.content else {
        panic!("a text");
    };
    let spans = content.mention_spans().as_slice();
    let spans: Vec<UserId> = spans.iter().map(|span| span.user_id).collect();
    assert_eq!(spans, [bob, dave.id], "no trace of carol");
    let change = MessageChange::text(MessageBody::new("@carol").unwrap());
    let now = Timestamp(5);
    let edited = edit(&mut store, visitor, sent.id, &change, now).unwrap();
    assert_eq!(edited.mentions, MentionSet::none());
    let company = Company::of([carol.id]);
    let seen = (visitor, &company);
    let edited = super::super::edit(&mut store, seen, sent.id, &change, now).unwrap();
    assert_eq!(edited.message.mentions, users(&[carol.id]));
}

#[test]
fn a_visitor_designates_only_whom_they_know_in_memory() {
    a_visitor_designates_only_whom_they_know(MemoryStore::default());
}

#[test]
fn a_visitor_designates_only_whom_they_know_in_sqlite() {
    a_visitor_designates_only_whom_they_know(sqlite());
}

#[test]
fn mentions_are_stored_counted_and_recomputed_in_memory() {
    mentions_are_stored_counted_and_recomputed(MemoryStore::default());
}

#[test]
fn mentions_are_stored_counted_and_recomputed_in_sqlite() {
    mentions_are_stored_counted_and_recomputed(sqlite());
}

#[test]
fn everyone_is_reserved_to_admins_in_memory() {
    everyone_is_reserved_to_admins(MemoryStore::default());
}

#[test]
fn everyone_is_reserved_to_admins_in_sqlite() {
    everyone_is_reserved_to_admins(sqlite());
}

#[test]
fn only_readers_are_mentioned_in_memory() {
    only_readers_are_mentioned(MemoryStore::default());
}

#[test]
fn only_readers_are_mentioned_in_sqlite() {
    only_readers_are_mentioned(sqlite());
}
