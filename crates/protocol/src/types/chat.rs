//! Chat types added by version 5: replies, reactions, pins, anchored
//! history and search (F206 to F224).

use serde::{Deserialize, Serialize};

use crate::constants::MAX_PINS_PER_CHANNEL;
use crate::error::ValidationError;
use crate::known::Named;
use crate::types::content::QuotedContent;
use crate::types::emoji::Emoji;
use crate::types::ids::{ChannelId, MessageId, UserId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::text::Nickname;

/// Message quoted by a reply, as seen by its recipient (F211 to F213). In
/// JSON: `{"state":"available",…}` or `{"state":"unavailable"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Reply {
    /// The recipient can read the quoted message.
    Available {
        /// Quoted message.
        message_id: MessageId,
        /// Its author.
        author_id: UserId,
        /// Current nickname of its author.
        author_nickname: Nickname,
        /// Its whole text, the name of its first file and the mention
        /// spans of the text: the client derives the excerpt from them. In
        /// JSON, the field `kind`, then `body`, `attachment` and
        /// `mention_spans`, or those of the note of a playback.
        #[serde(flatten)]
        content: QuotedContent,
    },
    /// Quoted message deleted, or unreadable for the recipient (F55).
    Unavailable,
}

/// Is the message pinned (F219)? In JSON: `"pinned"` or `"unpinned"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinState {
    /// Pinned by an admin.
    Pinned,
    /// Not pinned; default value.
    #[default]
    Unpinned,
}

/// Did the requester add this emoji (F206)? In JSON: `"reacted"` or
/// `"none"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnReaction {
    /// The requester reacted with this emoji.
    Reacted,
    /// They did not add it.
    None,
}

/// Reaction added or removed. In JSON: `"added"` or `"removed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionChange {
    /// Added.
    Added,
    /// Removed.
    Removed,
}

/// Number of people under an emoji. 0 only appears in
/// `reaction_changed` (the badge disappears) and in `reactors.total`.
/// In JSON: an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReactionCount(pub u32);

/// Reactions of an emoji under a message, as seen by the requester: only
/// exists in `history` (F206).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageReaction {
    /// Message.
    pub message_id: MessageId,
    /// Emoji.
    pub emoji: Emoji,
    /// Number of people, at least 1.
    pub count: ReactionCount,
    /// Did the requester add it?
    pub own: OwnReaction,
}

impl Named for MessageReaction {
    type Word = Emoji;
    const AT: &'static str = "/emoji";
}

/// Person who reacted (F208).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reactor {
    /// User.
    pub user_id: UserId,
    /// Their current nickname.
    pub nickname: Nickname,
}

/// Where a history page starts (F32, F214).
///
/// In JSON: `{"kind":"latest"}`, `{"kind":"before","message_id":7}`,
/// `{"kind":"after","message_id":7}` or `{"kind":"around","message_id":7}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HistoryAnchor {
    /// The most recent messages.
    Latest,
    /// Those immediately preceding this message, which may no longer
    /// exist: it is only a bound.
    Before {
        /// Bound.
        message_id: MessageId,
    },
    /// Those immediately following this message, which may no longer
    /// exist: it is only a bound.
    After {
        /// Bound.
        message_id: MessageId,
    },
    /// This message, at most the 25 before and the 24 after; it must
    /// exist and be readable.
    Around {
        /// Targeted message.
        message_id: MessageId,
    },
}

impl HistoryAnchor {
    /// Page preceding `before`, or the most recent without a bound:
    /// upward pagination, the only form of protocol 4.
    pub fn older_than(before: Option<MessageId>) -> Self {
        match before {
            Some(message_id) => Self::Before { message_id },
            None => Self::Latest,
        }
    }
}

/// Where to search (F220). In JSON: `{"kind":"channel","channel_id":2}` or
/// `{"kind":"server"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchScope {
    /// A single channel.
    Channel {
        /// Channel.
        channel_id: ChannelId,
    },
    /// Everything the session can read on the server.
    Server,
}

/// Rule of [`PinnedMessages`]: at most 50 messages, each once.
#[derive(Debug)]
pub enum PinnedMessagesRule {}
impl ListRule for PinnedMessagesRule {
    type Item = MessageId;
    const FIELD: &'static str = "pins";
    const MIN: usize = 0;
    const MAX: usize = MAX_PINS_PER_CHANNEL;
    fn check(items: &[MessageId]) -> Result<(), ValidationError> {
        unique_by(items, |id| *id, Self::FIELD)
    }
}

/// Pinned messages of a channel or of a conversation (F217, F218).
pub type PinnedMessages = BoundedList<PinnedMessagesRule>;
