//! Réponses (F211 à F215) : message visé, message cité vu par chaque
//! lecteur et compteur `replies`, mêmes scénarios en mémoire et en SQLite.

use disvoice_protocol::{MentionedUsers, Reply};

use super::*;

/// Répond à `target` dans `channel`.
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
        body: MessageBody::new(text).unwrap(),
        created_at: Timestamp(2_000),
        reply_to: Some(target),
    };
    send(store, author.viewer, &draft)
}

/// Message cité disponible, tel que rendu par le stockage.
fn quoting(message: &ChatMessage) -> Reply {
    Reply::Available {
        message_id: message.id,
        author_id: message.author_id,
        author_nickname: message.author_nickname.clone(),
        body: message.body.clone(),
    }
}

/// Non-lus d'un canal : (messages, `@pseudo`, `@tous`, réponses).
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

/// F211 : la cible doit être dans le même canal, exister et être lisible
/// par l'auteur de la réponse ; répondre à soi-même est permis.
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
    // Sous le plancher de carol, dans un canal « depuis l'arrivée ».
    let old = post(&mut store, member(alice), channel, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let carol = Requester {
        user_id: carol.id,
        viewer: viewer(Role::Member, carol.history_floor),
    };
    let refused = reply(&mut store, carol, channel, "non", old.id);
    assert!(matches!(refused, Err(ChatError::NotFound)));
    // Rien n'a été écrit par les envois refusés.
    let (page, _) = history(&store, member(alice).viewer, channel, None).unwrap();
    assert_eq!(page.len(), 1);
    let own = reply(&mut store, member(alice), channel, "moi encore", old.id).unwrap();
    assert_eq!(own.reply, Some(quoting(&old)));
}

/// F212, F213 : le message cité suit sa modification, puis devient
/// `unavailable` à sa suppression ; une réponse modifiée répond toujours
/// au même message.
fn quotes_follow_the_quoted_message<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let first = post(&mut store, member(alice), channel, "**question**");
    let answer = reply(&mut store, member(bob), channel, "réponse", first.id).unwrap();
    assert_eq!(answer.reply, Some(quoting(&first)));
    let plain = post(&mut store, member(bob), channel, "sans réponse");
    assert_eq!(plain.reply, None);
    let body = MessageBody::new("question corrigée").unwrap();
    let edited = edit(&mut store, member(alice), first.id, &body, Timestamp(3)).unwrap();
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[1].reply, Some(quoting(&edited)));
    let body = MessageBody::new("réponse modifiée").unwrap();
    let changed = edit(&mut store, member(bob), answer.id, &body, Timestamp(4)).unwrap();
    assert_eq!(changed.reply, Some(quoting(&edited)));
    delete(&mut store, member(alice), first.id).unwrap();
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[1].reply, Some(Reply::Unavailable));
    assert_eq!(page[0].reply, None);
}

/// F213, F55 : dans un canal « depuis l'arrivée », un lecteur arrivé après
/// le message cité le reçoit `unavailable`, un ancien `available`.
fn quotes_are_hidden_from_later_readers<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let old = post(&mut store, member(alice), channel, "avant carol");
    let carol = create_user(&mut store, 3, "carol");
    let answer = reply(&mut store, member(bob), channel, "réponse", old.id).unwrap();
    let carol_viewer = viewer(Role::Admin, carol.history_floor);
    let (page, _) = history(&store, carol_viewer, channel, None).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, answer.id);
    assert_eq!(page[0].reply, Some(Reply::Unavailable));
    let (page, _) = history(&store, member(bob).viewer, channel, None).unwrap();
    assert_eq!(page[0].reply, Some(quoting(&old)));
}

/// F215 : une réponse compte pour l'auteur du message cité, pas pour soi,
/// une seule fois avec une mention, et plus du tout une fois le message
/// cité supprimé ; `mark_read` la fait baisser.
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
    // Bob répond à son propre message : rien pour personne.
    reply(&mut store, member(bob), channel, "je me réponds", mine.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 1));
    assert_eq!(unread(&store, bob, channel).3, 0);
    // Alice se répond : ce n'est pas un non-lu pour elle.
    let own = reply(&mut store, member(alice), channel, "moi", question.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 1));
    assert_eq!(unread(&store, bob, channel), (2, 0, 0, 0));
    delete(&mut store, member(alice), question.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (4, 1, 1, 0));
    mark_read(&mut store, member(alice), channel, own.id).unwrap();
    assert_eq!(unread(&store, alice, channel), (0, 0, 0, 0));
}

/// Base incohérente : une réponse dont la cible est dans un autre canal
/// (écrite sans passer par `send`) lit sa cible comme absente, et ne
/// compte pas pour son auteur.
fn quotes_from_another_channel_are_unavailable<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let elsewhere = post(&mut store, member(alice), other, "ailleurs");
    let draft = MessageDraft {
        channel_id: channel,
        author_id: bob,
        body: MessageBody::new("réponse égarée").unwrap(),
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
