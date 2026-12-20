//! Tools for the conversation tests: open, hide and list the conversations
//! of a raw session, and look at what it received in the meantime.

#![allow(dead_code)]

use disvoice_protocol::{
    ChannelId, ClientMessage, Conversation, ConversationCursor, ConversationName,
    ConversationUpdateParts, DirectEvent, DirectRequest, ErrorCode, GroupInvitees, HistoryState,
    MessageId, ServerMessage, UserId,
};

use crate::files_common::Session;

/// `open_direct` with `user`: the conversation that follows the `ack`.
pub async fn open_direct(
    session: &mut Session,
    user_id: UserId,
) -> Result<Conversation, ErrorCode> {
    let request = ClientMessage::Direct(DirectRequest::OpenDirect { user_id });
    session.ask(request).await.0?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::Direct(DirectEvent::Conversation { .. })))
        .await;
    let ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) = answer else {
        unreachable!()
    };
    Ok(conversation)
}

/// Place of the direct message with `user`, opened.
pub async fn direct_with(session: &mut Session, user_id: UserId) -> ChannelId {
    open_direct(session, user_id)
        .await
        .unwrap()
        .parts()
        .channel_id
}

/// `hide_conversation`; `conversation_closed` follows the `ack`.
pub async fn hide(session: &mut Session, channel_id: ChannelId) -> Result<(), ErrorCode> {
    let request = ClientMessage::Direct(DirectRequest::HideConversation { channel_id });
    session.ask(request).await.0?;
    let closed = session
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::Direct(DirectEvent::ConversationClosed { .. })
            )
        })
        .await;
    assert_eq!(
        closed,
        ServerMessage::Direct(DirectEvent::ConversationClosed { channel_id })
    );
    Ok(())
}

/// A page of the list of conversations, and everything the session
/// received before it: the answer goes through the same queue as the
/// broadcasts, so what was broadcast before the request is in there.
pub struct Listed {
    pub conversations: Vec<Conversation>,
    pub state: HistoryState,
    pub before: Vec<ServerMessage>,
}

/// `fetch_conversations` after `before`.
pub async fn list_after(session: &mut Session, before: Option<ConversationCursor>) -> Listed {
    let request = ClientMessage::Direct(DirectRequest::FetchConversations { before });
    let (result, mut received) = session.ask(request).await;
    result.unwrap();
    loop {
        match session.next().await {
            ServerMessage::Direct(DirectEvent::Conversations {
                conversations,
                state,
                ..
            }) => {
                return Listed {
                    conversations: conversations.into_inner(),
                    state,
                    before: received,
                };
            }
            other => received.push(other),
        }
    }
}

/// First page of the list.
pub async fn list(session: &mut Session) -> Listed {
    list_after(session, None).await
}

/// Places of the conversations of a page, in order.
pub fn places(conversations: &[Conversation]) -> Vec<ChannelId> {
    conversations
        .iter()
        .map(|conversation| conversation.parts().channel_id)
        .collect()
}

/// Everything the session received until now: what was broadcast to it
/// before this call.
pub async fn received(session: &mut Session) -> Vec<ServerMessage> {
    list(session).await.before
}

/// Messages of the chat or of the conversations in this list: what a
/// session that reads nothing of a conversation must never receive.
pub fn chat_events(messages: &[ServerMessage]) -> Vec<&ServerMessage> {
    messages.iter().filter(|message| is_chat(message)).collect()
}

fn is_chat(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::MessageCreated { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::ReactionChanged { .. }
            | ServerMessage::ReactionCleared { .. }
            | ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::HistoryReset { .. }
            | ServerMessage::Direct(_)
    )
}

/// A request of protocol 9; its `ack` or its refusal.
pub async fn ask_direct(session: &mut Session, request: DirectRequest) -> Result<(), ErrorCode> {
    session.ask(ClientMessage::Direct(request)).await.0
}

/// `create_group` with `user_ids`: the conversation that follows the
/// `ack`.
pub async fn create_group(
    session: &mut Session,
    user_ids: &[UserId],
    name: Option<&str>,
) -> Result<Conversation, ErrorCode> {
    let request = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(user_ids.to_vec()).unwrap(),
        name: name.map(|name| ConversationName::new(name).unwrap()),
    };
    ask_direct(session, request).await?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::Direct(DirectEvent::Conversation { .. })))
        .await;
    let ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) = answer else {
        unreachable!()
    };
    Ok(conversation)
}

/// Place of a new group of `session` with `user_ids`, without name, where
/// the creator wrote a first message: it appears to every participant
/// (F322). An empty group is made by `create_group`.
pub async fn group_with(session: &mut Session, user_ids: &[UserId]) -> ChannelId {
    let place = create_group(session, user_ids, None)
        .await
        .unwrap()
        .parts()
        .channel_id;
    session.send(place, Some("bienvenue"), &[]).await.unwrap();
    place
}

/// `add_participant`.
pub async fn add(
    session: &mut Session,
    channel_id: ChannelId,
    user_id: UserId,
) -> Result<(), ErrorCode> {
    let request = DirectRequest::AddParticipant {
        channel_id,
        user_id,
    };
    ask_direct(session, request).await
}

/// `remove_participant`.
pub async fn remove(
    session: &mut Session,
    channel_id: ChannelId,
    user_id: UserId,
) -> Result<(), ErrorCode> {
    let request = DirectRequest::RemoveParticipant {
        channel_id,
        user_id,
    };
    ask_direct(session, request).await
}

/// `rename_conversation`.
pub async fn rename(
    session: &mut Session,
    channel_id: ChannelId,
    name: Option<&str>,
) -> Result<(), ErrorCode> {
    let name = name.map(|name| ConversationName::new(name).unwrap());
    let request = DirectRequest::RenameConversation { channel_id, name };
    ask_direct(session, request).await
}

/// `leave_conversation`.
pub async fn leave(session: &mut Session, channel_id: ChannelId) -> Result<(), ErrorCode> {
    ask_direct(session, DirectRequest::LeaveConversation { channel_id }).await
}

/// `typing`.
pub async fn typing(session: &mut Session, channel_id: ChannelId) -> Result<(), ErrorCode> {
    ask_direct(session, DirectRequest::Typing { channel_id }).await
}

/// `mark_read`.
pub async fn mark_read(
    session: &mut Session,
    channel_id: ChannelId,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let request = ClientMessage::MarkRead {
        channel_id,
        message_id,
    };
    session.ask(request).await.0
}

/// The `conversation_updated` of a list, as their parts.
pub fn updates(messages: &[ServerMessage]) -> Vec<ConversationUpdateParts> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::Direct(DirectEvent::ConversationUpdated(update)) => {
                Some(update.parts().clone())
            }
            _ => None,
        })
        .collect()
}

/// The `typing` of a list: (place, writer).
pub fn typings(messages: &[ServerMessage]) -> Vec<(ChannelId, UserId)> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::Direct(DirectEvent::Typing {
                channel_id,
                user_id,
            }) => Some((*channel_id, *user_id)),
            _ => None,
        })
        .collect()
}

/// The `read_receipt` of a list: (place, reader, message).
pub fn receipts(messages: &[ServerMessage]) -> Vec<(ChannelId, UserId, MessageId)> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::Direct(DirectEvent::ReadReceipt {
                channel_id,
                user_id,
                message_id,
            }) => Some((*channel_id, *user_id, *message_id)),
            _ => None,
        })
        .collect()
}

/// Identifiers of the participants of a conversation, in their order.
pub fn members(conversation: &Conversation) -> Vec<UserId> {
    conversation
        .parts()
        .participants
        .as_slice()
        .iter()
        .map(|participant| participant.user_id)
        .collect()
}

/// The conversation `channel` in the first page of the list of `session`.
pub async fn listed(session: &mut Session, channel: ChannelId) -> Option<Conversation> {
    list(session)
        .await
        .conversations
        .into_iter()
        .find(|conversation| conversation.parts().channel_id == channel)
}
