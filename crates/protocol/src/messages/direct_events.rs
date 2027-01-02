//! Messages of the server added by protocol 9: conversations, "typing",
//! read receipts, blocking, member search, picture and features of the
//! server (F315 to F340, F361 to F366).

use serde::{Deserialize, Serialize};

use crate::known::known_list;
use crate::types::avatar::AvatarId;
use crate::types::direct::{Conversation, ConversationList, ConversationUpdate};
use crate::types::direct_members::{BlockedUsers, MemberMatches, ServerFeatures};
use crate::types::ids::{ChannelId, MessageId, UserId};
use crate::types::model::HistoryState;
use crate::types::values::RequestId;

/// Message of protocol 9, tagged by the `type` field; carried by
/// `ServerMessage::Direct`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DirectEvent {
    // --- Conversations (F315 to F325) ---
    /// Answer to `open_direct` and `create_group`, to the requester only,
    /// right after the `ack`.
    Conversation {
        /// Answered request.
        request_id: RequestId,
        /// Opened or created conversation.
        conversation: Conversation,
    },
    /// Answer to `fetch_conversations`: at most 50, bounded by
    /// `MAX_PAGE_BYTES`.
    Conversations {
        /// Answered request.
        request_id: RequestId,
        /// Conversations, by decreasing activity.
        #[serde(deserialize_with = "known_list")]
        conversations: ConversationList,
        /// Are there older conversations left?
        state: HistoryState,
    },
    /// The conversation appears for this participant: group created,
    /// addition to a group, first message of a direct message, message in
    /// a hidden conversation. Sent before the `message_created` that makes
    /// it appear.
    ConversationOpened {
        /// Conversation.
        conversation: Conversation,
    },
    /// Participants, name, manager or state of a conversation changed,
    /// sent to its connected participants. In JSON, the fields
    /// `channel_id`, `name`, `manager`, `participants`, `state` and
    /// `change`.
    ConversationUpdated(ConversationUpdate),
    /// The conversation disappears for this participant: they left, were
    /// removed, or hid it.
    ConversationClosed {
        /// Conversation.
        channel_id: ChannelId,
    },

    // --- "Typing" and read receipts (F327, F328) ---
    /// This member is writing, sent to the other participants connected
    /// for whom the conversation is not hidden.
    Typing {
        /// Conversation.
        channel_id: ChannelId,
        /// Writing member.
        user_id: UserId,
    },
    /// This member read up to this message, sent to the other connected
    /// participants.
    ReadReceipt {
        /// Conversation.
        channel_id: ChannelId,
        /// Reader.
        user_id: UserId,
        /// Last read message.
        message_id: MessageId,
    },

    // --- Blocking and member search (F321, F335) ---
    /// Answer to `fetch_blocked`, to the requester only.
    BlockedUsers {
        /// Answered request.
        request_id: RequestId,
        /// At most 100, by nickname.
        users: BlockedUsers,
    },
    /// Answer to `search_members`.
    Members {
        /// Answered request.
        request_id: RequestId,
        /// At most 25, by nickname; neither the requester nor the banned.
        members: MemberMatches,
    },

    // --- Server (F340, F361 to F366) ---
    /// The picture of the server changed, sent to every session: replaces
    /// `photo` of `welcome`.
    ServerPhotoChanged {
        /// New picture; `null`: none, or disabled. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        photo: Option<AvatarId>,
    },
    /// The features of the server changed, sent to everyone: replaces
    /// `features` of `welcome`.
    ServerFeaturesChanged {
        /// New features.
        features: ServerFeatures,
    },
}
