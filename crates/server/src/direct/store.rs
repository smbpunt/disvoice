//! What is read of a conversation for one of its participants, and the
//! refusals of the conversation requests. The conversations live in SQLite
//! only (`storage::sqlite::conversations`): no storage trait without a
//! second implementation.

use disvoice_protocol::{
    ChannelId, ChatMessage, ConversationKind, ConversationName, ErrorCode, Participant, Timestamp,
    UnreadCount, UserId,
};

use crate::rights::direct::Seat;
use crate::storage::StoreError;

/// A conversation as stored, seen by one of its participants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConversationRow {
    /// Place of chat.
    pub(crate) channel: ChannelId,
    /// Direct message or group.
    pub(crate) kind: ConversationKind,
    /// Name of a group.
    pub(crate) name: Option<ConversationName>,
    /// Manager of a group.
    pub(crate) manager: Option<UserId>,
    /// Creation.
    pub(crate) created_at: Timestamp,
    /// Last message sent, or creation.
    pub(crate) activity_at: Timestamp,
    /// Participants, by arrival then identifier, with their nickname and
    /// picture of the moment.
    pub(crate) participants: Vec<Participant>,
    /// Seat of the participant who reads.
    pub(crate) seat: Seat,
    /// Last message above their floor, as stored (quoted message not
    /// filtered yet).
    pub(crate) last_message: Option<ChatMessage>,
    /// Their unread (F324).
    pub(crate) unread: UnreadCount,
}

/// Refused request on a conversation.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DirectError {
    /// Unknown member, or conversation unknown to the requester (F330).
    #[error("conversation or member not found")]
    NotFound,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<DirectError> for ErrorCode {
    fn from(error: DirectError) -> Self {
        match error {
            DirectError::NotFound => ErrorCode::NotFound,
            DirectError::Store(error) => crate::net::internal(error),
        }
    }
}
