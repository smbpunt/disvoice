use disvoice_protocol::{
    ChannelId, MentionSet, MentionedUsers, MessageBody, Nickname, Timestamp, UnreadCount,
};

use super::super::ChannelChat;
use super::*;

const ME: u64 = 1;
const BOB: u64 = 2;

fn id(id: u64) -> MessageId {
    MessageId::new(id).unwrap()
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn message(message: u64, author: u64) -> ChatMessage {
    ChatMessage {
        id: id(message),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: user(author),
        author_nickname: Nickname::new(if author == ME { "alice" } else { "bob" }).unwrap(),
        body: MessageBody::new(format!("message {message}")).unwrap(),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: MentionSet::none(),
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
    }
}

/// Réponse de `author` au message `cited` de `cited_author`.
fn reply(message_id: u64, author: u64, cited: u64, cited_author: u64) -> ChatMessage {
    let mut reply = message(message_id, author);
    let quoted = message(cited, cited_author);
    reply.reply = Some(Reply::Available {
        message_id: quoted.id,
        author_id: quoted.author_id,
        author_nickname: quoted.author_nickname,
        body: quoted.body,
    });
    reply
}

fn mentioning_me(mut message: ChatMessage) -> ChatMessage {
    message.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    message
}

/// Chat dont les messages de 1 à 9 sont chargés.
fn chat() -> ChannelChat {
    let mut chat = ChannelChat::default();
    (1..10).for_each(|n| {
        chat.window
            .created(message(n, if n % 2 == 0 { BOB } else { ME }))
    });
    chat
}

fn quote(chat: &ChannelChat, message: u64) -> Option<Reply> {
    chat.window.get(id(message))?.reply.clone()
}

/// F215 : une réponse d'un autre à un de mes messages compte ; pas la
/// mienne, pas une réponse au message d'un autre, pas un message cité
/// illisible.
#[test]
fn only_a_readable_reply_of_someone_else_to_me_counts() {
    let mut chat = chat();
    chat.created(reply(20, BOB, 1, ME), user(ME));
    chat.created(reply(21, ME, 3, ME), user(ME));
    chat.created(reply(22, BOB, 2, BOB), user(ME));
    let mut hidden = message(23, BOB);
    hidden.reply = Some(Reply::Unavailable);
    chat.created(hidden, user(ME));
    assert_eq!(chat.unread_replies(), 1);
    assert_eq!(chat.last_reply().map(|m| m.id), Some(id(20)));
}

/// F215 : comme le serveur, une réponse qui me mentionne aussi (ou porte
/// `@tous`) est une mention, comptée une fois ; modifiée pour me
/// mentionner, elle passe des réponses aux mentions.
#[test]
fn a_reply_that_mentions_me_is_counted_once_as_a_mention() {
    let mut chat = chat();
    chat.created(mentioning_me(reply(20, BOB, 1, ME)), user(ME));
    let mut everyone = reply(21, BOB, 1, ME);
    everyone.mentions = MentionSet::Everyone;
    chat.created(everyone, user(ME));
    assert_eq!(chat.unread_replies(), 0);
    assert_eq!(chat.unread_mentions(), 2);
    chat.created(reply(22, BOB, 3, ME), user(ME));
    assert_eq!((chat.unread_replies(), chat.unread_mentions()), (1, 2));
    chat.edited(mentioning_me(reply(22, BOB, 3, ME)), user(ME));
    assert_eq!((chat.unread_replies(), chat.unread_mentions()), (0, 3));
}

/// F215, F35 : `welcome` annonce les réponses d'avant la session ; la
/// lecture les solde avec celles reçues depuis.
#[test]
fn replies_before_the_session_are_read_with_the_others() {
    let mut chat = ChannelChat::with_unread(&UnreadCount {
        channel_id: ChannelId::new(1).unwrap(),
        count: 4,
        mentions: 1,
        everyone_mentions: 0,
        replies: 2,
    });
    chat.created(reply(20, BOB, 1, ME), user(ME));
    chat.created(reply(21, BOB, 1, ME), user(ME));
    assert_eq!(chat.unread_replies(), 4);
    chat.mark_read(id(20));
    assert_eq!(chat.unread_replies(), 1);
    assert_eq!(chat.last_reply().map(|m| m.id), Some(id(21)));
    chat.mark_read(id(21));
    assert_eq!(chat.unread_replies(), 0);
    assert_eq!(chat.last_reply(), None);
}

/// F212 : la ligne du message cité suit sa modification, pour toutes les
/// réponses chargées qui le citent.
#[test]
fn the_quote_follows_an_edit_of_the_cited_message() {
    let mut chat = chat();
    chat.created(reply(20, BOB, 1, ME), user(ME));
    chat.created(reply(21, BOB, 1, ME), user(ME));
    chat.created(reply(22, BOB, 3, ME), user(ME));
    let mut edited = message(1, ME);
    edited.body = MessageBody::new("nouveau texte").unwrap();
    chat.edited(edited, user(ME));
    for reply in [20, 21] {
        assert!(matches!(
            quote(&chat, reply),
            Some(Reply::Available { body, .. }) if body.as_str() == "nouveau texte"
        ));
    }
    assert!(matches!(
        quote(&chat, 22),
        Some(Reply::Available { body, .. }) if body.as_str() == "message 3"
    ));
    assert_eq!(chat.unread_replies(), 3, "modifier le cité ne lit rien");
}

/// F213, F215 : le message cité supprimé, ses réponses disent « Message
/// supprimé » et ne me préviennent plus ; les autres restent.
#[test]
fn a_deleted_cited_message_becomes_unavailable_and_stops_notifying() {
    let mut chat = chat();
    chat.created(reply(20, BOB, 1, ME), user(ME));
    chat.created(reply(21, BOB, 3, ME), user(ME));
    chat.created(reply(22, BOB, 1, ME), user(ME));
    chat.deleted(id(1));
    assert_eq!(quote(&chat, 20), Some(Reply::Unavailable));
    assert_eq!(quote(&chat, 22), Some(Reply::Unavailable));
    assert!(matches!(quote(&chat, 21), Some(Reply::Available { .. })));
    assert_eq!(chat.unread_replies(), 1);
    assert_eq!(chat.last_reply().map(|m| m.id), Some(id(21)));
    chat.deleted(id(21));
    assert_eq!(chat.unread_replies(), 0);
    assert_eq!(chat.last_reply(), None);
}

/// F170 : une réponse reçue fil détaché n'est pas dans la fenêtre ; elle
/// est gardée en entier pour l'accueil.
#[test]
fn the_last_reply_is_kept_whole_when_the_thread_is_detached() {
    let mut chat = ChannelChat::default();
    chat.requested(disvoice_protocol::HistoryAnchor::Around { message_id: id(2) });
    let page = [message(3, ME), message(2, BOB), message(1, ME)];
    chat.page_received(crate::state::window::Page {
        messages: &page,
        older: disvoice_protocol::HistoryState::Complete,
        newer: disvoice_protocol::HistoryState::More,
    });
    chat.created(reply(30, BOB, 1, ME), user(ME));
    assert!(chat.window.get(id(30)).is_none(), "fil détaché");
    assert_eq!(chat.last_reply().map(|m| m.id), Some(id(30)));
}
