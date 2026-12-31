//! The list of the conversations (F323, F324): pages of
//! `fetch_conversations`, a conversation that appears, unread at the
//! connection.

use disvoice_protocol::{
    CONVERSATION_PAGE_SIZE, ChannelId, Conversation, ConversationCursor, ConversationKind,
    ConversationList, DirectEvent, ErrorCode, HistoryState, MAX_PAGE_BYTES,
    MAX_UNREAD_CONVERSATIONS, RequestId, ServerMessage, UnreadCount, UserId,
};

use super::{features, run, send_to, view};
use crate::chat::{Keep, fit, split_page};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::{self, Listing};

/// `fetch_conversations`: the 50 conversations of the list of the
/// requester after `before`, by decreasing activity, bounded by
/// `MAX_PAGE_BYTES`; `more` if some remain (F323). Direct messages
/// disabled: an empty page; groups disabled: no group (F340).
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    before: Option<ConversationCursor>,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let now = context.clock.now();
    let rows = run(context, move |db| {
        let features = features(db)?;
        if direct::enabled(features, ConversationKind::Direct).is_err() {
            return Ok(Vec::new());
        }
        let groups = direct::enabled(features, ConversationKind::Group).is_ok();
        let page = (before, CONVERSATION_PAGE_SIZE + 1);
        Ok(db.conversations(user, page, groups, now)?)
    })
    .await?;
    let (rows, state) = split_page(rows, CONVERSATION_PAGE_SIZE);
    let conversations = rows
        .into_iter()
        .map(view::conversation)
        .collect::<Result<Vec<_>, _>>()
        .map_err(internal)?;
    let (conversations, state) = bounded(conversations, state, request_id);
    let event = DirectEvent::Conversations {
        request_id,
        conversations: ConversationList::new(conversations).map_err(internal)?,
        state,
    };
    send_to(context, user, event).await
}

/// Keeps the first conversations whose frame fits in `MAX_PAGE_BYTES`, at
/// least one.
fn bounded(
    mut conversations: Vec<Conversation>,
    state: HistoryState,
    request_id: RequestId,
) -> (Vec<Conversation>, HistoryState) {
    let sizes: Vec<usize> = conversations
        .iter()
        .map(|conversation| serde_json::to_vec(conversation).map_or(usize::MAX, |b| b.len() + 1))
        .collect();
    let budget = MAX_PAGE_BYTES.saturating_sub(envelope_bytes(request_id));
    let kept = fit(&sizes, budget, Keep::First);
    if kept.end < conversations.len() {
        conversations.truncate(kept.end);
        return (conversations, HistoryState::More);
    }
    (conversations, state)
}

/// Bytes of a `conversations` frame without conversation.
fn envelope_bytes(request_id: RequestId) -> usize {
    let Ok(conversations) = ConversationList::new(Vec::new()) else {
        return usize::MAX;
    };
    let empty = ServerMessage::Direct(DirectEvent::Conversations {
        request_id,
        conversations,
        state: HistoryState::Complete,
    });
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// `conversation_opened` to `user`, for whom conversation `channel` appears
/// (first message of a conversation, message in a hidden conversation,
/// arrival in a group, F322, F325); nothing if they are offline, nor while
/// the group is still pending for them (F322).
pub(crate) async fn announce_opened(
    context: &Context,
    user: UserId,
    channel: ChannelId,
) -> Result<(), ErrorCode> {
    let now = context.clock.now();
    let row = run(context, move |db| Ok(db.conversation(channel, user, now)?)).await?;
    let Some(row) = row.filter(|row| row.seat.listing != Listing::Pending) else {
        return Ok(());
    };
    let conversation = view::conversation(row).map_err(internal)?;
    send_to(
        context,
        user,
        DirectEvent::ConversationOpened { conversation },
    )
    .await
}

/// Unread of the 100 most recently active conversations of the list of
/// `user` that have some, for `welcome` and `view_refreshed` (F324): none
/// while direct messages are disabled, and no group while groups are
/// (F340).
pub(crate) async fn unread_for(
    context: &Context,
    user: UserId,
) -> Result<Vec<UnreadCount>, ErrorCode> {
    run(context, move |db| {
        let features = features(db)?;
        if direct::enabled(features, ConversationKind::Direct).is_err() {
            return Ok(Vec::new());
        }
        let groups = direct::enabled(features, ConversationKind::Group).is_ok();
        Ok(db.conversation_unread(user, MAX_UNREAD_CONVERSATIONS, groups)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        ChannelId, ChatMessage, ConversationKind, ConversationParts, ConversationState, MentionSet,
        MessageBody, MessageContent, MessageId, Nickname, Participant, Participants, PinState,
        Timestamp, UserId,
    };

    use super::*;

    /// A direct message whose last message has `chars` characters.
    fn conversation(id: u64, chars: usize) -> Conversation {
        let channel_id = ChannelId::new(id).unwrap();
        let participant = |user: u64| Participant {
            user_id: UserId::new(user).unwrap(),
            nickname: Nickname::new(format!("u{user}")).unwrap(),
            avatar: None,
            joined_at: Timestamp(0),
            seen: None,
        };
        let last = ChatMessage {
            id: MessageId::new(id).unwrap(),
            channel_id,
            author_id: UserId::new(1).unwrap(),
            author_role: disvoice_protocol::RoleId::new(4).unwrap(),
            author_nickname: Nickname::new("u1").unwrap(),
            author_avatar: None,
            content: MessageContent::text(MessageBody::new("a".repeat(chars)).unwrap()),
            created_at: Timestamp(0),
            edited_at: None,
            mentions: MentionSet::none(),
            reply: None,
            pin: PinState::Unpinned,
            link_preview: None,
        };
        Conversation::new(ConversationParts {
            channel_id,
            kind: ConversationKind::Direct,
            name: None,
            manager: None,
            participants: Participants::new(vec![participant(1), participant(2)]).unwrap(),
            state: ConversationState::Open,
            created_at: Timestamp(0),
            activity_at: Timestamp(0),
            last_message: Some(last),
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

    /// F323: a page that would not fit in a frame is cut, and says that
    /// more remain.
    #[test]
    fn pages_are_bounded_in_bytes() {
        let request = RequestId(1);
        let small: Vec<_> = (1..=3).map(|id| conversation(id, 10)).collect();
        let (kept, state) = bounded(small, HistoryState::Complete, request);
        assert_eq!((kept.len(), state), (3, HistoryState::Complete));
        let large: Vec<_> = (1..=50).map(|id| conversation(id, 2000)).collect();
        let (kept, state) = bounded(large, HistoryState::Complete, request);
        assert!(kept.len() < 50 && !kept.is_empty(), "{}", kept.len());
        assert_eq!(state, HistoryState::More);
        let list = ConversationList::new(kept).unwrap();
        let frame = ServerMessage::Direct(DirectEvent::Conversations {
            request_id: request,
            conversations: list,
            state,
        });
        assert!(serde_json::to_vec(&frame).unwrap().len() <= MAX_PAGE_BYTES);
    }
}
