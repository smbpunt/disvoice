//! Conversations as the server gives them, for the tests.

use disvoice_protocol::{
    ChannelId, ChatMessage, Conversation, ConversationChange, ConversationKind, ConversationName,
    ConversationParts, ConversationState, ConversationUpdate, ConversationUpdateParts, MessageBody,
    MessageId, Nickname, Participant, Participants, Timestamp, UnreadCount, UserId,
};

/// Participant `user` named `nickname`, without a picture.
pub(crate) fn participant(user: u64, nickname: &str) -> Participant {
    Participant {
        user_id: UserId::new(user).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        avatar: None,
        joined_at: Timestamp(1_000),
        seen: None,
    }
}

/// Message `id` of `author` (named `nickname`) in `place`, at `at`.
pub(crate) fn said(id: u64, place: u64, (author, nickname): (u64, &str), at: i64) -> ChatMessage {
    ChatMessage {
        mentions: disvoice_protocol::MentionSet::none(),
        id: MessageId::new(id).unwrap(),
        channel_id: ChannelId::new(place).unwrap(),
        author_id: UserId::new(author).unwrap(),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new(nickname).unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new(format!("message {id}")).unwrap(),
        ),
        created_at: Timestamp(at),
        edited_at: None,
        pin: disvoice_protocol::PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

/// Direct message `place` between `me` and `other`, active at `at`,
/// with its last message and `unread` unread.
pub(crate) fn direct(
    place: u64,
    (me, other): (Participant, Participant),
    at: i64,
    (last, unread): (Option<ChatMessage>, u64),
) -> Conversation {
    let channel_id = ChannelId::new(place).unwrap();
    Conversation::new(ConversationParts {
        channel_id,
        kind: ConversationKind::Direct,
        name: None,
        manager: None,
        participants: Participants::new(vec![me, other]).unwrap(),
        state: ConversationState::Open,
        created_at: Timestamp(1_000),
        activity_at: Timestamp(at),
        last_message: last,
        unread: UnreadCount {
            channel_id,
            count: unread,
            mentions: 0,
            everyone_mentions: 0,
            replies: 0,
        },
    })
    .unwrap()
}

/// Group `place` of `me` and two others, managed by me, without a
/// message.
pub(crate) fn group(place: u64, me: Participant) -> Conversation {
    let manager = me.user_id;
    group_of(
        place,
        vec![me, participant(80, "chloe"), participant(81, "dan")],
        (manager, None),
    )
}

/// Group `place` of `participants` (by arrival), with its manager and
/// name, without a message.
pub(crate) fn group_of(
    place: u64,
    participants: Vec<Participant>,
    (manager, name): (UserId, Option<&str>),
) -> Conversation {
    let channel_id = ChannelId::new(place).unwrap();
    Conversation::new(ConversationParts {
        channel_id,
        kind: ConversationKind::Group,
        name: name.map(|name| ConversationName::new(name).unwrap()),
        manager: Some(manager),
        participants: Participants::new(participants).unwrap(),
        state: ConversationState::Open,
        created_at: Timestamp(1_000),
        activity_at: Timestamp(1_000),
        last_message: None,
        unread: UnreadCount {
            channel_id,
            count: 0,
            mentions: 0,
            everyone_mentions: 0,
            replies: 0,
        },
    })
    .unwrap()
}

/// What changed in `conversation`, now with `participants`, its manager
/// and name.
pub(crate) fn update_of(
    conversation: &Conversation,
    participants: Vec<Participant>,
    (manager, name): (UserId, Option<&str>),
    change: ConversationChange,
) -> ConversationUpdate {
    ConversationUpdate::new(ConversationUpdateParts {
        channel_id: conversation.parts().channel_id,
        name: name.map(|name| ConversationName::new(name).unwrap()),
        manager: Some(manager),
        participants: Participants::new(participants).unwrap(),
        state: ConversationState::Open,
        change,
    })
    .unwrap()
}
