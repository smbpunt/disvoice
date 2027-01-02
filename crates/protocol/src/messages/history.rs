//! Page of the history of a channel or of a conversation (F32, F214).

use serde::{Deserialize, Serialize};

use crate::known::known_elements;
use crate::types::chat::{MessageReaction, PinnedMessages};
use crate::types::ids::ChannelId;
use crate::types::model::{ChatMessage, HistoryState};

/// `history`: answer to `fetch_history`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    /// Channel concerned.
    pub channel_id: ChannelId,
    /// At most 50, newest first, and fewer beyond `MAX_PAGE_BYTES`.
    pub messages: Vec<ChatMessage>,
    /// Are there older messages left?
    pub older: HistoryState,
    /// Are there more recent messages left?
    pub newer: HistoryState,
    /// Reactions of the messages of the page, as seen by the requester; for a
    /// message, by the oldest reaction still present.
    #[serde(deserialize_with = "known_elements")]
    pub reactions: Vec<MessageReaction>,
    /// Pinned messages of the channel or of the conversation that the
    /// requester can read, on this page or not (F218).
    pub pins: PinnedMessages,
}
