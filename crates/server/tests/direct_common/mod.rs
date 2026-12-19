//! Tools for the conversation tests: open, hide and list the conversations
//! of a raw session, and look at what it received in the meantime.

#![allow(dead_code)]

use disvoice_protocol::{
    ChannelId, ClientMessage, Conversation, ConversationCursor, DirectEvent, DirectRequest,
    ErrorCode, HistoryState, ServerMessage, UserId,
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
