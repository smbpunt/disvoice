//! Replies (F211 to F215): targeted message, quoted message seen by each
//! reader and `replies` counter, same scenarios in memory and in SQLite.

use disvoice_protocol::{MentionedUsers, Reply};

use super::*;

/// Replies to `target` in `channel`.
fn reply<S: Store>(
    store: &mut S,
    author: Requester,
    channel: ChannelId,
    text: &str,
    target: MessageId,
) -> Result<ChatMessage, ChatError> {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author.user_id,
        body: Some(MessageBody::new(text).unwrap()),
        created_at: Timestamp(2_000),
        reply_to: Some(target),
    };
    send(store, author.viewer, &draft, &MessageFiles::Nothing).map(|posted| posted.message)
}

/// Available quoted message, as returned by the storage.
fn quoting(message: &ChatMessage) -> Reply {
    Reply::Available {
        message_id: message.id,
        author_id: message.author_id,
        author_nickname: message.author_nickname.clone(),
        content: disvoice_protocol::QuotedContent::of(&message.content),
    }
}

/// Unread counts of a channel: (messages, `@nickname`, `@tous`, replies).
fn unread(store: &impl ReadStateStore, user: UserId, channel: ChannelId) -> (u64, u64, u64, u64) {
    store
        .unread_counts(user, HistoryFloor::default())
        .unwrap()
        .into_iter()
        .find(|count| count.channel_id == channel)
        .map_or((0, 0, 0, 0), |count| {
            (
                count.count,
                count.mentions,
                count.everyone_mentions,
                count.replies,
            )
        })
}

/// F211: the target must be in the same channel, exist and be readable
/// by the author of the reply; replying to oneself is allowed.
fn reply_targets_are_checked<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let elsewhere = post(&mut store, member(alice), other, "ailleurs");
    let refused = reply(&mut store, member(bob), channel, "non", elsewhere.id);
    assert!(matches!(refused, Err(ChatError::NotFound)));
    let gone = post(&mut store, member(alice), channel, "bientôt supprimé");
    delete(&mut store, member(alice), gone.id).unwrap();
    let refused = reply(&mut store, member(bob), channel, "non", gone.id);
    assert!(matches!(refused, Err(ChatError::NotFound)));
    let unknown = MessageId::new(999).unwrap();
    let refused = reply(&mut store, member(bob), channel, "non", unknown);
    assert!(matches!(refused, Err(ChatError::NotFound)));
    // Under carol's floor, in a "since arrival" channel.
    let old = post(&mut store, member(alice), channel, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let carol = Requester {
        user_id: carol.id,
        viewer: viewer(Powers::member(), carol.history_floor),
        now: Timestamp(0),
    };
    let refused = reply(&mut store, carol, channel, "non", old.id);
    assert!(matches!(refused, Err(ChatError::NotFound)));
    // Nothing was written by the refused sends.
    let (page, _) = history(&store, member(alice).viewer, channel, None).unwrap();
    assert_eq!(page.len(), 1);
    let own = reply(&mut store, member(alice), channel, "moi encore", old.id).unwrap();
    assert_eq!(own.reply, Some(quoting(&old)));
}

/// F212, F213: the quoted message follows its edit, then becomes
/// `unavailable` when deleted; an edited reply still replies
/// to the same message.
fn quotes_follow_the_quoted_message<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let first = post(&mut store, member(alice), channel, "**question**");
    let answer = reply(&mut store, member(bob), channel, "réponse", first.id).unwrap();
    assert_eq!(answer.reply, Some(quoting(&first)));
    let plain = post(&mut store, member(bob), channel, "sans réponse");
    assert_eq!(plain.reply, None);
    let body = MessageBody::new("question corrigée").unwrap();
    let edited = edit(
        &mut store,
        member(alice),
        first.id,
        &MessageChange::text(body.clone()),
        Timestamp(3),
    )
    .unwrap();
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[1].reply, Some(quoting(&edited)));
    let body = MessageBody::new("réponse modifiée").unwrap();
    let changed = edit(
        &mut store,
        member(bob),
        answer.id,
        &MessageChange::text(body.clone()),
        Timestamp(4),
    )
    .unwrap();
    assert_eq!(changed.reply, Some(quoting(&edited)));
    delete(&mut store, member(alice), first.id).unwrap();
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[1].reply, Some(Reply::Unavailable));
    assert_eq!(page[0].reply, None);
}

/// F213, F55: in a "since arrival" channel, a reader who arrived after
/// the quoted message receives it `unavailable`, an older one `available`.
fn quotes_are_hidden_from_later_readers<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let old = post(&mut store, member(alice), channel, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let answer = reply(&mut store, member(bob), channel, "réponse", old.id).unwrap();
    let carol_viewer = viewer(Powers::admin(), carol.history_floor);
    let (page, _) = history(&store, carol_viewer, channel, None).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, answer.id);
    assert_eq!(page[0].reply, Some(Reply::Unavailable));
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[0].reply, Some(quoting(&old)));
}

/// F215: a reply counts for the author of the quoted message, not for oneself,
/// only once with a mention, and not at all once the quoted
/// message is deleted; `mark_read` lowers it.
fn replies_are_counted_for_the_quoted_author<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let question = post(&mut store, member(alice), channel, "question");
    let mine = post(&mut store, member(bob), channel, "de bob");
    mark_read(&mut store, member(alice), channel, mine.id).unwrap();
    reply(&mut store, member(bob), channel, "réponse", question.id).unwrap();
    let named = reply(
        &mut store,
        member(bob),
        channel,
        "@alice voilà",
        question.id,
    )
    .unwrap();
    assert_eq!(
        named.mentions,
        MentionSet::Users {
            users: MentionedUsers::new(vec![alice]).unwrap()
        }
    );
    reply(&mut store, admin(bob), channel, "@tous et toi", question.id).unwrap();
    // Bob replies to his own message: nothing for anyone.
    reply(&mut store, member(bob), channel, "je me réponds", mine.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 1));
    assert_eq!(unread(&store, bob, channel).3, 0);
    // Alice replies to herself: this is not an unread for her.
    let own = reply(&mut store, member(alice), channel, "moi", question.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 1));
    assert_eq!(unread(&store, bob, channel), (2, 0, 0, 0));
    delete(&mut store, member(alice), question.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 0));
    mark_read(&mut store, member(alice), channel, own.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (0, 0, 0, 0));
}

/// Inconsistent database: a reply whose target is in another channel
/// (written without going through `send`) reads its target as absent, and does not
/// count for its author.
fn quotes_from_another_channel_are_unavailable<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let elsewhere = post(&mut store, member(alice), other, "ailleurs");
    let draft = MessageDraft {
        channel_id: channel,
        author_id: bob,
        body: Some(MessageBody::new("réponse égarée").unwrap()),
        created_at: Timestamp(3_000),
        reply_to: Some(elsewhere.id),
    };
    let id = store.insert_message(&draft).unwrap();
    let (page, _) = history(&store, member(alice).viewer, channel, None).unwrap();
    assert_eq!(page[0].id, id);
    assert_eq!(page[0].reply, Some(Reply::Unavailable));
    assert_eq!(unread(&store, alice, channel), (1, 0, 0, 0));
}

#[test]
fn quotes_from_another_channel_are_unavailable_in_memory() {
    quotes_from_another_channel_are_unavailable(MemoryStore::default());
}

#[test]
fn quotes_from_another_channel_are_unavailable_in_sqlite() {
    quotes_from_another_channel_are_unavailable(sqlite());
}

#[test]
fn reply_targets_are_checked_in_memory() {
    reply_targets_are_checked(MemoryStore::default());
}

#[test]
fn reply_targets_are_checked_in_sqlite() {
    reply_targets_are_checked(sqlite());
}

#[test]
fn quotes_follow_the_quoted_message_in_memory() {
    quotes_follow_the_quoted_message(MemoryStore::default());
}

#[test]
fn quotes_follow_the_quoted_message_in_sqlite() {
    quotes_follow_the_quoted_message(sqlite());
}

#[test]
fn quotes_are_hidden_from_later_readers_in_memory() {
    quotes_are_hidden_from_later_readers(MemoryStore::default());
}

#[test]
fn quotes_are_hidden_from_later_readers_in_sqlite() {
    quotes_are_hidden_from_later_readers(sqlite());
}

#[test]
fn replies_are_counted_for_the_quoted_author_in_memory() {
    replies_are_counted_for_the_quoted_author(MemoryStore::default());
}

#[test]
fn replies_are_counted_for_the_quoted_author_in_sqlite() {
    replies_are_counted_for_the_quoted_author(sqlite());
}
