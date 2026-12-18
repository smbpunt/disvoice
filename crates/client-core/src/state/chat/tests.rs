use super::*;
use disvoice_protocol::{MessageBody, Nickname, Timestamp};

fn message(id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        id: MessageId::new(id).unwrap(),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: UserId::new(author).unwrap(),
        author_nickname: Nickname::new("auteur").unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new("texte").unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        mentions: disvoice_protocol::MentionSet::none(),
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
    }
}

fn me() -> UserId {
    UserId::new(1).unwrap()
}

#[test]
fn messages_of_others_are_unread_until_marked() {
    let mut chat = ChannelChat::with_unread(&UnreadCount {
        channel_id: ChannelId::new(1).unwrap(),
        count: 2,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    });
    chat.created(message(10, 2), me());
    chat.created(message(11, 1), me());
    chat.created(message(12, 3), me());
    assert_eq!(chat.unread(), 4);
    chat.deleted(MessageId::new(12).unwrap());
    assert_eq!(chat.unread(), 3);
    chat.mark_read(MessageId::new(10).unwrap());
    assert_eq!(chat.unread(), 0);
    chat.created(message(13, 2), me());
    assert_eq!(chat.unread(), 1);
}

/// F170: the text of a mention is known only for those received
/// during the session; the most recent one, `@all` included, until
/// it is read.
#[test]
fn the_last_mention_is_known_only_for_this_session() {
    let mut chat = ChannelChat::with_unread(&UnreadCount {
        channel_id: ChannelId::new(1).unwrap(),
        count: 3,
        mentions: 2,
        everyone_mentions: 1,
        replies: 0,
    });
    assert_eq!(
        chat.last_mention(),
        None,
        "counters only before the session"
    );
    let mut personal = message(10, 2);
    personal.mentions = MentionSet::Users {
        users: disvoice_protocol::MentionedUsers::new(vec![me()]).unwrap(),
    };
    let mut everyone = message(11, 2);
    everyone.mentions = MentionSet::Everyone;
    chat.created(personal, me());
    chat.created(everyone, me());
    chat.created(message(12, 2), me());
    assert_eq!(chat.last_mention().map(|m| m.id.get()), Some(11));
    chat.mark_read(MessageId::new(11).unwrap());
    assert_eq!(chat.last_mention(), None);
}

#[test]
fn history_pages_fill_in_without_unread() {
    let mut chat = ChannelChat::default();
    chat.created(message(50, 2), me());
    let page = [message(49, 2), message(48, 2)];
    chat.add_page(&page, HistoryState::More);
    assert_eq!(chat.window().oldest(), MessageId::new(48).ok());
    assert!(!chat.window().start_reached());
    let ids: Vec<u64> = chat.messages().map(|m| m.id.get()).collect();
    assert_eq!(ids, [48, 49, 50]);
    assert_eq!(chat.unread(), 1);
    chat.add_page(&[], HistoryState::Complete);
    assert!(chat.window().start_reached());
}

#[test]
fn edits_replace_known_messages_only() {
    let mut chat = ChannelChat::default();
    chat.created(message(5, 2), me());
    let mut edited = message(5, 2);
    edited.edited_at = Some(Timestamp(9));
    chat.edited(edited.clone(), me());
    chat.edited(message(6, 2), me());
    assert_eq!(chat.messages().collect::<Vec<_>>(), [&edited]);
}

/// F35, F214: while the window is detached, a received message
/// stays unread without entering the window.
#[test]
fn a_message_received_while_detached_is_unread_but_not_loaded() {
    let mut chat = ChannelChat::default();
    let target = MessageId::new(20).unwrap();
    chat.requested(HistoryAnchor::Around { message_id: target });
    let page = [message(21, 2), message(20, 2), message(19, 2)];
    chat.page_received(Page {
        messages: &page,
        older: HistoryState::More,
        newer: HistoryState::More,
    });
    assert_eq!(chat.window().place(), WindowPlace::Detached);
    chat.created(message(90, 2), me());
    assert_eq!(chat.unread(), 1);
    assert_eq!(chat.window().newest(), MessageId::new(21).ok());
}

/// F170, F214: a mention received while the window is detached
/// keeps its text for the "mentioned you" entry, follows its edits, and
/// disappears when deleted or read.
#[test]
fn a_mention_received_while_detached_keeps_its_text() {
    let mut chat = ChannelChat::default();
    let target = MessageId::new(20).unwrap();
    chat.requested(HistoryAnchor::Around { message_id: target });
    let page = [message(21, 2), message(20, 2)];
    chat.page_received(Page {
        messages: &page,
        older: HistoryState::More,
        newer: HistoryState::More,
    });
    let mut mention = message(90, 2);
    mention.mentions = MentionSet::Everyone;
    chat.created(mention.clone(), me());
    assert_eq!(chat.window().get(mention.id), None);
    assert_eq!(chat.last_mention(), Some(&mention));
    mention.content = disvoice_protocol::MessageContent::text(MessageBody::new("corrigé").unwrap());
    chat.edited(mention.clone(), me());
    assert_eq!(
        chat.last_mention().map(|known| known.content.body_text()),
        Some("corrigé")
    );
    let mut older = message(80, 2);
    older.mentions = MentionSet::Everyone;
    chat.created(older, me());
    assert_eq!(chat.last_mention(), Some(&mention));
    chat.deleted(mention.id);
    // The other mention, also received while detached, is only known
    // by its count.
    assert_eq!(chat.last_mention(), None);
    assert_eq!(chat.unread_mentions(), 1);
    chat.created(mention.clone(), me());
    chat.mark_read(mention.id);
    assert_eq!(chat.last_mention(), None);
}
