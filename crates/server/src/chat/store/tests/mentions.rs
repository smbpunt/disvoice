//! Mentions enregistrées avec leur message, recalculées à la modification
//! et comptées dans les non-lus : mêmes scénarios en mémoire et en SQLite
//! (F112, F114, F116).

use disvoice_protocol::MentionedUsers;

use super::*;
use crate::moderation::AdminKeys;

fn users(ids: &[UserId]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.to_vec()).unwrap(),
    }
}

/// Non-lus d'un canal : (messages, mentions `@pseudo`, mentions `@tous`).
fn unread(store: &impl ReadStateStore, user: UserId, channel: ChannelId) -> (u64, u64, u64) {
    store
        .unread_counts(user, HistoryFloor::default())
        .unwrap()
        .into_iter()
        .find(|count| count.channel_id == channel)
        .map_or((0, 0, 0), |count| {
            (count.count, count.mentions, count.everyone_mentions)
        })
}

/// La mention est rendue avec le message, comptée à part des non-lus, et
/// recalculée quand le message change ; l'auteur ne se mentionne pas.
fn mentions_are_stored_counted_and_recomputed<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let sent = post(&mut store, member(alice), channel, "@bob @alice on y va ?");
    assert_eq!(sent.mentions, users(&[bob]));
    post(&mut store, member(alice), channel, "sans mention");
    assert_eq!(unread(&store, bob, channel), (2, 1, 0));
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[1].mentions, users(&[bob]));
    let body = MessageBody::new("finalement non").unwrap();
    let edited = edit(&mut store, member(alice), sent.id, &body, Timestamp(5)).unwrap();
    assert_eq!(edited.mentions, MentionSet::none());
    assert_eq!(unread(&store, bob, channel), (2, 0, 0));
    let body = MessageBody::new("@BOB finalement oui").unwrap();
    let edited = edit(&mut store, member(alice), sent.id, &body, Timestamp(6)).unwrap();
    assert_eq!(edited.mentions, users(&[bob]));
    mark_read(&mut store, member(bob), channel, edited.id).unwrap();
    assert_eq!(unread(&store, bob, channel), (1, 0, 0));
}

/// F114, F152 : `@tous` d'un admin compte pour chaque lecteur, à part des
/// mentions `@pseudo` ; d'un membre, ce n'est que du texte.
fn everyone_is_reserved_to_admins<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let plain = post(&mut store, member(alice), channel, "@tous ce soir ?");
    assert_eq!(plain.mentions, MentionSet::none());
    let loud = post(&mut store, admin(alice), channel, "@tous ce soir !");
    assert_eq!(loud.mentions, MentionSet::Everyone);
    assert_eq!(unread(&store, bob, channel), (2, 0, 1));
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[0].mentions, MentionSet::Everyone);
    post(&mut store, member(alice), channel, "@bob à toi");
    assert_eq!(unread(&store, bob, channel), (3, 1, 1));
}

/// F116 : un membre n'est pas mentionné dans un canal réservé ; un
/// arrivant n'est pas mentionné par la modification d'un message antérieur
/// à son arrivée en « depuis l'arrivée ».
fn only_readers_are_mentioned<S: Setup + AdminKeys>(mut store: S) {
    let (alice, bob, public, _) = prepare(&mut store);
    let dave = create_user(&mut store, 4, "dave");
    store
        .add_admin_key(&PublicKey::from_bytes([4; 32]), Timestamp(0))
        .unwrap();
    let reserved = create_channel(
        &mut store,
        "admins",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let sent = post(&mut store, admin(alice), reserved, "@bob @dave réunion");
    assert_eq!(sent.mentions, users(&[dave.id]));
    let old = post(&mut store, member(alice), public, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let body = MessageBody::new("@carol tu vois ça ?").unwrap();
    let edited = edit(&mut store, member(alice), old.id, &body, Timestamp(9)).unwrap();
    assert_eq!(edited.mentions, MentionSet::none());
    let recent = post(&mut store, member(bob), public, "@carol et maintenant ?");
    assert_eq!(recent.mentions, users(&[carol.id]));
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
