//! Reactions (F206 to F210): add, remove, limit of 5 emojis, removal
//! for everyone, who reacted, history badges and rights, same
//! scenarios in memory and in SQLite.

use disvoice_protocol::{
    Emoji, History, MAX_PAGE_BYTES, MAX_REACTORS, OwnReaction, PinnedMessages, ReactionChange,
    ReactionCount, ServerMessage,
};

use super::*;
use crate::chat::reactions::store::{Changed, add, clear, reactors, remove};
use disvoice_protocol::ErrorCode;

fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

fn added(channel: ChannelId, count: u32) -> Option<Changed> {
    Some(Changed {
        channel,
        change: ReactionChange::Added,
        count: ReactionCount(count),
    })
}

fn removed(channel: ChannelId, count: u32) -> Option<Changed> {
    Some(Changed {
        channel,
        change: ReactionChange::Removed,
        count: ReactionCount(count),
    })
}

/// History badges: (emoji, count, "I reacted") per message.
fn badges<S: Store>(
    store: &S,
    reader: Requester,
    channel: ChannelId,
) -> Vec<(MessageId, String, u32, OwnReaction)> {
    let page = crate::chat::history::history(store, reader, channel, HistoryAnchor::Latest);
    page.unwrap()
        .reactions
        .into_iter()
        .map(|seen| {
            let text = seen.emoji.as_str().to_owned();
            (seen.message_id, text, seen.count.0, seen.own)
        })
        .collect()
}

/// F207: add, add twice (no effect), remove, remove twice
/// (no effect); the count follows.
fn add_remove_and_add_twice<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "salut").id;
    let thumbs = emoji("👍");
    assert_eq!(
        add(&mut store, member(alice), id, thumbs).unwrap(),
        added(channel, 1)
    );
    assert_eq!(add(&mut store, member(alice), id, thumbs).unwrap(), None);
    assert_eq!(
        add(&mut store, member(bob), id, thumbs).unwrap(),
        added(channel, 2)
    );
    assert_eq!(
        remove(&mut store, member(alice), id, thumbs).unwrap(),
        removed(channel, 1)
    );
    assert_eq!(remove(&mut store, member(alice), id, thumbs).unwrap(), None);
    assert_eq!(
        remove(&mut store, member(bob), id, thumbs).unwrap(),
        removed(channel, 0)
    );
    assert!(store.reactions_of(id).unwrap().is_empty());
}

/// F209: the 5th emoji passes, the 6th does not; a carried emoji passes at 5; a
/// place comes back when an emoji has nobody anymore; two tones of the same
/// emoji take two places.
fn five_emojis_at_most<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "vote").id;
    for text in ["👍", "👍🏽", "😀", "🔥"] {
        add(&mut store, member(alice), id, emoji(text)).unwrap();
    }
    assert_eq!(
        add(&mut store, member(bob), id, emoji("👀")).unwrap(),
        added(channel, 1)
    );
    let sixth = add(&mut store, member(bob), id, emoji("🚀"));
    assert!(matches!(sixth, Err(ChatError::ReactionLimitReached)));
    assert_eq!(
        add(&mut store, member(bob), id, emoji("👍🏽")).unwrap(),
        added(channel, 2)
    );
    assert_eq!(store.reactions_of(id).unwrap().len(), 6);
    remove(&mut store, member(alice), id, emoji("🔥")).unwrap();
    assert_eq!(
        add(&mut store, member(bob), id, emoji("🚀")).unwrap(),
        added(channel, 1)
    );
    let seventh = add(&mut store, member(alice), id, emoji("🔥"));
    assert!(matches!(seventh, Err(ChatError::ReactionLimitReached)));
}

/// F210: an admin removes the emoji for everyone; a member is refused; an
/// absent emoji has no effect.
fn clear_is_for_admins<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "x").id;
    let (thumbs, party) = (emoji("👍"), emoji("🎉"));
    add(&mut store, member(alice), id, thumbs).unwrap();
    add(&mut store, member(bob), id, thumbs).unwrap();
    add(&mut store, member(bob), id, party).unwrap();
    let refused = clear(&mut store, member(bob), id, thumbs);
    assert!(matches!(refused, Err(ChatError::Forbidden(_))));
    assert_eq!(
        clear(&mut store, admin(bob), id, thumbs).unwrap(),
        Some(channel)
    );
    assert_eq!(clear(&mut store, admin(bob), id, thumbs).unwrap(), None);
    let left = store.reactions_of(id).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].emoji, party);
}

/// F208: the first 50 to have reacted, in order, and the total; absent
/// emoji: empty list and 0.
fn reactors_are_the_first_fifty<S: Setup>(mut store: S) {
    let (alice, _, channel, _) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "populaire").id;
    let thumbs = emoji("👍");
    let people: Vec<UserId> = (0..51u8)
        .map(|n| create_user(&mut store, 10 + n, &format!("u{n}")).id)
        .collect();
    for user in &people[..3] {
        add(&mut store, member(*user), id, thumbs).unwrap();
    }
    let (three, total) = reactors(&store, member(alice), id, thumbs).unwrap();
    let ids: Vec<UserId> = three.iter().map(|reactor| reactor.user_id).collect();
    assert_eq!((ids.as_slice(), total), (&people[..3], ReactionCount(3)));
    assert_eq!(three[0].nickname.as_str(), "u0");
    for user in &people[3..] {
        add(&mut store, member(*user), id, thumbs).unwrap();
    }
    let (fifty, total) = reactors(&store, member(alice), id, thumbs).unwrap();
    let ids: Vec<UserId> = fifty.iter().map(|reactor| reactor.user_id).collect();
    assert_eq!(
        (ids.as_slice(), total),
        (&people[..MAX_REACTORS], ReactionCount(51))
    );
    let (none, total) = reactors(&store, member(alice), id, emoji("🎉")).unwrap();
    assert_eq!((none.len(), total), (0, ReactionCount(0)));
}

/// F206: history badges ordered by the oldest reaction
/// still present, "I reacted" specific to the reader.
fn history_carries_ordered_reactions<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let first = post(&mut store, member(alice), channel, "un").id;
    let second = post(&mut store, member(alice), channel, "deux").id;
    add(&mut store, member(bob), first, emoji("🎉")).unwrap();
    add(&mut store, member(alice), first, emoji("👍")).unwrap();
    add(&mut store, member(alice), first, emoji("🎉")).unwrap();
    add(&mut store, member(bob), second, emoji("🔥")).unwrap();
    let reacted = OwnReaction::Reacted;
    let seen = badges(&store, member(alice), channel);
    assert_eq!(
        seen,
        [
            (second, "🔥".to_owned(), 1, OwnReaction::None),
            (first, "🎉".to_owned(), 2, reacted),
            (first, "👍".to_owned(), 1, reacted),
        ]
    );
    // The first to have put 🎉 removes theirs: 👍 becomes the oldest.
    remove(&mut store, member(bob), first, emoji("🎉")).unwrap();
    let seen = badges(&store, member(bob), channel);
    assert_eq!(seen[1], (first, "👍".to_owned(), 1, OwnReaction::None));
    assert_eq!(seen[2], (first, "🎉".to_owned(), 1, OwnReaction::None));
}

/// Reactions count in the page size: 50 messages of
/// 700 characters fit alone in 48 KiB, no longer with 5 badges
/// each; the frame stays under the limit.
fn reactions_count_in_the_page_size<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let text = "a".repeat(680);
    let ids: Vec<MessageId> = (0..50)
        .map(|_| post(&mut store, member(alice), channel, &text).id)
        .collect();
    let reader = member(bob);
    let page = |store: &S| {
        crate::chat::history::history(store, reader, channel, HistoryAnchor::Latest).unwrap()
    };
    assert_eq!(page(&store).messages.len(), 50);
    for id in &ids {
        for text in ["👍", "👍🏽", "😀", "🔥", "👀"] {
            add(&mut store, member(bob), *id, emoji(text)).unwrap();
        }
    }
    let found = page(&store);
    assert!(found.messages.len() < 50, "{}", found.messages.len());
    assert_eq!(found.older, HistoryState::More);
    assert_eq!(found.reactions.len(), found.messages.len() * 5);
    let frame = ServerMessage::History(History {
        channel_id: channel,
        messages: found.messages,
        older: found.older,
        newer: found.newer,
        reactions: found.reactions,
        pins: PinnedMessages::default(),
    });
    let bytes = serde_json::to_vec(&frame).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} bytes");
}

/// Error code sent to the client.
fn code<T>(result: Result<T, ChatError>) -> Result<(), ErrorCode> {
    result.map(|_| ()).map_err(ErrorCode::from)
}

/// Reacting requires being able to read the message: reserved channel or message
/// under the floor, `NotFound`, like an unknown identifier. Nothing is
/// written. The guest is seen in `message_rights`.
fn unreadable_messages_take_no_reaction<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let reserved = create_channel(
        &mut store,
        "secret",
        HistoryMode::Full,
        ChannelAudience::Admins,
    );
    let secret = post(&mut store, admin(bob), reserved, "secret").id;
    let old = post(&mut store, member(alice), channel, "avant carol").id;
    let carol = create_user(&mut store, 3, "carol");
    let carol = Requester {
        user_id: carol.id,
        viewer: viewer(Powers::member(), carol.history_floor),
        now: Timestamp(0),
    };
    let thumbs = emoji("👍");
    let unknown = MessageId::new(999).unwrap();
    for (who, id) in [
        (member(alice), secret),
        (carol, old),
        (member(alice), unknown),
    ] {
        let not_found = Err(ErrorCode::NotFound);
        assert_eq!(code(add(&mut store, who, id, thumbs)), not_found, "{id}");
        assert_eq!(code(reactors(&store, who, id, thumbs)), not_found, "{id}");
    }
    let cleared = clear(&mut store, admin(alice), unknown, thumbs);
    assert!(matches!(cleared, Err(ChatError::NotFound)));
    assert!(store.reactions_of(secret).unwrap().is_empty());
    assert!(store.reactions_of(old).unwrap().is_empty());
}

/// F207: deleting a message or its channel deletes its reactions; a
/// reaction is neither an unread nor a mention.
fn reactions_follow_their_message<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let id = post(&mut store, member(alice), channel, "un").id;
    let before = store.unread_counts(alice, HistoryFloor::default()).unwrap();
    add(&mut store, member(bob), id, emoji("👍")).unwrap();
    assert_eq!(
        store.unread_counts(alice, HistoryFloor::default()).unwrap(),
        before
    );
    assert_eq!(
        crate::chat::history::history(&store, member(alice), channel, HistoryAnchor::Latest)
            .unwrap()
            .messages[0]
            .edited_at,
        None
    );
    delete(&mut store, member(alice), id).unwrap();
    assert!(store.reactions_of(id).unwrap().is_empty());
    let elsewhere = post(&mut store, member(alice), other, "ailleurs").id;
    add(&mut store, member(bob), elsewhere, emoji("👍")).unwrap();
    store.delete_channel(other).unwrap();
    assert!(store.reactions_of(elsewhere).unwrap().is_empty());
}

#[test]
fn add_remove_twice_in_memory() {
    add_remove_and_add_twice(MemoryStore::default());
}

#[test]
fn add_remove_twice_in_sqlite() {
    add_remove_and_add_twice(sqlite());
}

#[test]
fn five_emojis_in_memory() {
    five_emojis_at_most(MemoryStore::default());
}

#[test]
fn five_emojis_in_sqlite() {
    five_emojis_at_most(sqlite());
}

#[test]
fn clear_in_memory() {
    clear_is_for_admins(MemoryStore::default());
}

#[test]
fn clear_in_sqlite() {
    clear_is_for_admins(sqlite());
}

#[test]
fn reactors_in_memory() {
    reactors_are_the_first_fifty(MemoryStore::default());
}

#[test]
fn reactors_in_sqlite() {
    reactors_are_the_first_fifty(sqlite());
}

#[test]
fn history_reactions_in_memory() {
    history_carries_ordered_reactions(MemoryStore::default());
}

#[test]
fn history_reactions_in_sqlite() {
    history_carries_ordered_reactions(sqlite());
}

#[test]
fn page_size_in_memory() {
    reactions_count_in_the_page_size(MemoryStore::default());
}

#[test]
fn page_size_in_sqlite() {
    reactions_count_in_the_page_size(sqlite());
}

#[test]
fn unreadable_in_memory() {
    unreadable_messages_take_no_reaction(MemoryStore::default());
}

#[test]
fn unreadable_in_sqlite() {
    unreadable_messages_take_no_reaction(sqlite());
}

#[test]
fn cascade_in_memory() {
    reactions_follow_their_message(MemoryStore::default());
}

#[test]
fn cascade_in_sqlite() {
    reactions_follow_their_message(sqlite());
}
