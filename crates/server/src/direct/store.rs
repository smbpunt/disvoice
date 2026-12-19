//! What is read of a conversation for one of its participants, and the
//! refusals of the conversation requests. The conversations live in SQLite
//! only (`storage::sqlite::conversations`): no storage trait without a
//! second implementation.

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, ConversationKind, ConversationName, ConversationState,
    ErrorCode, Nickname, Participant, Timestamp, UnreadCount, UserId,
};

use crate::rights::direct::{BlockRefusal, DirectRefusal, GroupRefusal, Seat};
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
    /// Read only for its reader: the other member of a direct message is
    /// banned (F332).
    pub(crate) state: ConversationState,
    /// Creation.
    pub(crate) created_at: Timestamp,
    /// Last message sent, or creation.
    pub(crate) activity_at: Timestamp,
    /// Participants, by arrival then identifier, with their nickname and
    /// picture of the moment, and their reading as the reader may see it.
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

/// A member as a search could find them (F321).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberRow {
    /// Member.
    pub(crate) user_id: UserId,
    /// Nickname of the moment.
    pub(crate) nickname: Nickname,
    /// Picture of the moment.
    pub(crate) avatar: Option<AvatarId>,
    /// Banned now.
    pub(crate) banned: bool,
    /// Refuses new direct messages.
    pub(crate) refuses: bool,
    /// Their direct message with the requester was written to once.
    pub(crate) written: bool,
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
    /// Blocked, refused, banned, read only or disabled (F332 to F340).
    #[error("refused: {0:?}")]
    Refused(DirectRefusal),
    /// Blocking oneself, or more than 100 members (F335).
    #[error("block refused: {0:?}")]
    Block(BlockRefusal),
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

impl From<DirectRefusal> for DirectError {
    fn from(refusal: DirectRefusal) -> Self {
        DirectError::Refused(refusal)
    }
}

impl From<BlockRefusal> for DirectError {
    fn from(refusal: BlockRefusal) -> Self {
        DirectError::Block(refusal)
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
            DirectError::Refused(refusal) => refusal.into(),
            DirectError::Block(refusal) => refusal.into(),
            DirectError::Store(error) => crate::net::internal(error),
        }
    }
}
