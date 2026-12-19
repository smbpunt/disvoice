//! What is read of a conversation for one of its participants, and the
//! refusals of the conversation requests. The conversations live in SQLite
//! only (`storage::sqlite::conversations`): no storage trait without a
//! second implementation.

use disvoice_protocol::{
    ChannelId, ChatMessage, ConversationKind, ConversationName, ErrorCode, Participant, Timestamp,
    UnreadCount, UserId,
};

use crate::rights::direct::{GroupRefusal, Seat};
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

/// What decides who manages a conversation (F318).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Head {
    /// Direct message or group.
    pub(crate) kind: ConversationKind,
    /// Name of a group.
    pub(crate) name: Option<ConversationName>,
    /// Manager of a group.
    pub(crate) manager: Option<UserId>,
}

/// Refused request on a conversation.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DirectError {
    /// Unknown member, or conversation unknown to the requester (F330).
    #[error("conversation or member not found")]
    NotFound,
    /// Managing a group without being its manager (F318).
    #[error("not the manager")]
    Forbidden,
    /// Leaving a direct message, removing oneself, `typing` in a channel.
    #[error("invalid state")]
    InvalidState,
    /// The group already has 10 participants (F318).
    #[error("group full")]
    Full,
    /// A member would take part in more than 100 groups (F318).
    #[error("group limit reached")]
    LimitReached,
    /// A request the protocol cannot check: the requester among the
    /// invitees of a group (F318).
    #[error("invalid frame")]
    Malformed,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<GroupRefusal> for DirectError {
    fn from(refusal: GroupRefusal) -> Self {
        match refusal {
            GroupRefusal::NotFound => DirectError::NotFound,
            GroupRefusal::Forbidden => DirectError::Forbidden,
            GroupRefusal::InvalidState => DirectError::InvalidState,
        }
    }
}

impl From<DirectError> for ErrorCode {
    fn from(error: DirectError) -> Self {
        match error {
            DirectError::NotFound => ErrorCode::NotFound,
            DirectError::Forbidden => ErrorCode::Forbidden,
            DirectError::InvalidState => ErrorCode::InvalidState,
            DirectError::Full => ErrorCode::ConversationFull,
            DirectError::LimitReached => ErrorCode::ConversationLimitReached,
            DirectError::Malformed => ErrorCode::MalformedMessage,
            DirectError::Store(error) => crate::net::internal(error),
        }
    }
}
