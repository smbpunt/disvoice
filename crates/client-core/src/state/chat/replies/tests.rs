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
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new(if author == ME { "alice" } else { "bob" }).unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new(format!("message {message}")).unwrap(),
        ),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: MentionSet::none(),
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

/// Reply by `author` to the message `cited` of `cited_author`.
fn reply(message_id: u64, author: u64, cited: u64, cited_author: u64) -> ChatMessage {
    let mut reply = message(message_id, author);
    let quoted = message(cited, cited_author);
    reply.reply = Some(Reply::Available {
        message_id: quoted.id,
        author_id: quoted.author_id,
        author_nickname: quoted.author_nickname,
        content: disvoice_protocol::QuotedContent::of(&quoted.content),
    });
    reply
}

fn mentioning_me(mut message: ChatMessage) -> ChatMessage {
    message.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap(),
    };
    message
}

/// Chat whose messages 1 to 9 are loaded.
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

/// F215: a reply from someone else to one of my messages counts; not
/// mine, not a reply to someone else's message, not an unreadable
/// quoted message.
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

/// F215: like the server, a reply that also mentions me (or carries
/// `@all`) is a mention, counted once; edited to
/// mention me, it moves from the replies to the mentions.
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

/// F215, F35: `welcome` announces the replies from before the session;
/// reading settles them with those received since.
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

/// F212: the quoted message's line follows its edit, for all the
/// loaded replies that quote it.
#[test]
fn the_quote_follows_an_edit_of_the_cited_message() {
    let mut chat = chat();
    chat.created(reply(20, BOB, 1, ME), user(ME));
    chat.created(reply(21, BOB, 1, ME), user(ME));
    chat.created(reply(22, BOB, 3, ME), user(ME));
    let mut edited = message(1, ME);
    edited.content =
        disvoice_protocol::MessageContent::text(MessageBody::new("nouveau texte").unwrap());
    chat.edited(edited, user(ME));
    for reply in [20, 21] {
        assert!(matches!(
            quote(&chat, reply),
            Some(Reply::Available { content, .. }) if content.as_text().unwrap().body_text() == "nouveau texte"
        ));
    }
    assert!(matches!(
        quote(&chat, 22),
        Some(Reply::Available { content, .. }) if content.as_text().unwrap().body_text() == "message 3"
    ));
    assert_eq!(
        chat.unread_replies(),
        3,
        "editing the quoted message reads nothing"
    );
}

/// F213, F215: the quoted message deleted, its replies say "Message
/// deleted" and no longer notify me; the others stay.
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

/// F170: a reply received while the window is detached is not in the window; it
/// is kept whole for the welcome.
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
    assert!(chat.window.get(id(30)).is_none(), "detached window");
    assert_eq!(chat.last_reply().map(|m| m.id), Some(id(30)));
}
