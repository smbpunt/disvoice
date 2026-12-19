//! Requests added by protocol 9: conversations, "typing", blocking, member
//! search and picture of the server (F315 to F340, F361 to F366).

use serde::{Deserialize, Serialize};

use crate::types::direct::{ConversationCursor, ConversationName};
use crate::types::direct_members::{DirectPolicy, GroupInvitees, MemberQuery};
use crate::types::ids::{ChannelId, UploadId, UserId};

/// Request of protocol 9, tagged by the `type` field; carried by
/// `ClientMessage::Direct`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DirectRequest {
    // --- Conversations (F315 to F325) ---
    /// Opens the direct message with this member: the existing one, or a
    /// new one (F322); answer `conversation`.
    OpenDirect {
        /// Other member.
        user_id: UserId,
    },
    /// Creates a group with these members, managed by the requester
    /// (F318); answer `conversation`.
    CreateGroup {
        /// 2 to 9 other members.
        user_ids: GroupInvitees,
        /// Name; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        name: Option<ConversationName>,
    },
    /// Adds a member to a group (its manager).
    AddParticipant {
        /// Group.
        channel_id: ChannelId,
        /// Added member.
        user_id: UserId,
    },
    /// Removes another participant from a group (its manager).
    RemoveParticipant {
        /// Group.
        channel_id: ChannelId,
        /// Removed participant.
        user_id: UserId,
    },
    /// Renames a group or removes its name (its manager).
    RenameConversation {
        /// Group.
        channel_id: ChannelId,
        /// New name; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        name: Option<ConversationName>,
    },
    /// Leaves a group (F319).
    LeaveConversation {
        /// Group.
        channel_id: ChannelId,
    },
    /// Hides a conversation from one's list (F325).
    HideConversation {
        /// Conversation.
        channel_id: ChannelId,
    },
    /// Requests a page of one's conversations not hidden, by decreasing
    /// activity; answer `conversations`.
    FetchConversations {
        /// Conversations after this one; `null`: the most recent. The field
        /// is required.
        #[serde(deserialize_with = "Option::deserialize")]
        before: Option<ConversationCursor>,
    },

    // --- "Typing" (F327) ---
    /// The session is writing in this conversation.
    Typing {
        /// Conversation.
        channel_id: ChannelId,
    },

    // --- Blocking and direct message policy (F335 to F339) ---
    /// Blocks this member.
    BlockUser {
        /// Member.
        user_id: UserId,
    },
    /// Unblocks this member.
    UnblockUser {
        /// Member.
        user_id: UserId,
    },
    /// Requests the list of one's blocked members; answer
    /// `blocked_users`.
    FetchBlocked,
    /// Accepts or refuses new direct messages.
    SetDirectPolicy {
        /// New policy.
        policy: DirectPolicy,
    },
    /// Searches a member of the server by nickname (F321); answer
    /// `members`.
    SearchMembers {
        /// Searched text.
        query: MemberQuery,
    },

    // --- Picture of the server (F361 to F366, admins) ---
    /// Makes this upload of target `server_photo` the picture of the
    /// server; the previous one is erased.
    SetServerPhoto {
        /// Complete upload.
        upload_id: UploadId,
    },
    /// Removes the picture of the server.
    RemoveServerPhoto,
}
