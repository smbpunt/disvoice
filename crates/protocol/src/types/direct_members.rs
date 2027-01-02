//! Who can write to whom (F321, F335 to F340, F373, F378): direct message
//! policy, blocking, member search, server features and the weight of the
//! direct messages.

use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_BLOCKED, MAX_CONVERSATION_PARTICIPANTS, MAX_DIRECT_PEERS, MAX_MEMBER_QUERY_CHARS,
    MEMBER_SEARCH_SIZE,
};
use crate::error::ValidationError;
use crate::types::avatar::AvatarId;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::UserId;
use crate::types::lists::{BoundedList, ListRule, ordered_by, unique_by};
use crate::types::profile::FeatureState;
use crate::types::text::{BoundedText, Edges, Lines, Nickname, TextRule};

/// Does the member accept direct messages (F339)? In JSON:
/// `"everyone"` or `"nobody"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectPolicy {
    /// Every member can write to them; default value.
    #[default]
    Everyone,
    /// Only admins can write to them in a direct message, one already open
    /// included; the groups already shared stay open.
    Nobody,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// What the requester can do from the profile of a member (F378). In
/// JSON: `"available"`, `"refused"` or `"banned"`. A block never shows in
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectAvailability {
    /// A direct message can be opened; always on one's own profile.
    Available,
    /// The member refuses direct messages and the requester is not an
    /// admin, whether they already wrote to each other or not.
    Refused,
    /// The member is banned.
    Banned,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Rule for a member search: 1 to 32 characters, one line, not
/// whitespace-only (F321).
#[derive(Debug)]
pub enum MemberQueryRule {}
impl TextRule for MemberQueryRule {
    const FIELD: &'static str = "query";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_MEMBER_QUERY_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Free;
}

/// Text of a search of a member by nickname (F321).
pub type MemberQuery = BoundedText<MemberQueryRule>;

/// Member found by `search_members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberMatch {
    /// Member.
    pub user_id: UserId,
    /// Nickname.
    pub nickname: Nickname,
    /// Profile picture; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
    /// Can the requester write to them?
    pub direct: DirectAvailability,
}

/// Member blocked by the session (F335).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedUser {
    /// Member.
    pub user_id: UserId,
    /// Nickname.
    pub nickname: Nickname,
    /// Profile picture; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
}

/// Rule for the number of messages of a direct message: at least 1.
#[derive(Debug)]
pub enum PeerMessagesRule {}
impl RangeRule for PeerMessagesRule {
    const FIELD: &'static str = "messages";
    const MIN: u64 = 1;
    const MAX: u64 = u32::MAX as u64;
}

/// Number of messages present in a direct message (F373).
pub type PeerMessages = BoundedInt<PeerMessagesRule>;

/// Member with whom the session has a direct message (F373).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DirectPeer {
    /// Other member of the direct message.
    pub user_id: UserId,
    /// Messages present in it.
    pub messages: PeerMessages,
}

/// Features of the server: direct messages, its picture, the link previews,
/// music and videos (F340, F366, F399, F542, F546). All enabled by default,
/// but what needs the music program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ServerFeatures {
    /// Direct messages.
    pub direct_messages: FeatureState,
    /// Groups, inside direct messages.
    pub groups: FeatureState,
    /// Picture of the server.
    pub server_photo: FeatureState,
    /// Link previews (F399).
    pub link_previews: FeatureState,
    /// Music and videos in the voice channels (F542).
    pub playback: FeatureState,
    /// What needs the music program: music, search by title, playlists
    /// (F546). Enabled only while the program is there and `playback` is
    /// enabled.
    pub music: FeatureState,
}

impl Default for ServerFeatures {
    fn default() -> Self {
        Self {
            direct_messages: FeatureState::Enabled,
            groups: FeatureState::Enabled,
            server_photo: FeatureState::Enabled,
            link_previews: FeatureState::Enabled,
            playback: FeatureState::Enabled,
            music: FeatureState::Disabled,
        }
    }
}

/// Weight of the direct messages, in `storage` (F369).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DirectStorage {
    /// Conversations that exist.
    pub conversations: u64,
    /// Their messages.
    pub messages: u64,
    /// Their files.
    pub files: u64,
    /// Size of their files on the disk, in bytes.
    pub bytes: u64,
}

/// Rule of [`GroupInvitees`]: 2 to 9 members, each once.
#[derive(Debug)]
pub enum GroupInviteesRule {}
impl ListRule for GroupInviteesRule {
    type Item = UserId;
    const FIELD: &'static str = "user_ids";
    const MIN: usize = 2;
    const MAX: usize = MAX_CONVERSATION_PARTICIPANTS - 1;
    fn check(items: &[UserId]) -> Result<(), ValidationError> {
        unique_by(items, |id| *id, Self::FIELD)
    }
}

/// Other members of a group being created (F318).
pub type GroupInvitees = BoundedList<GroupInviteesRule>;

/// Rule of [`BlockedIds`]: at most 100, by increasing identifier.
#[derive(Debug)]
pub enum BlockedIdsRule {}
impl ListRule for BlockedIdsRule {
    type Item = UserId;
    const FIELD: &'static str = "blocked";
    const MIN: usize = 0;
    const MAX: usize = MAX_BLOCKED;
    fn check(items: &[UserId]) -> Result<(), ValidationError> {
        ordered_by(items, |first, second| first < second, Self::FIELD)
    }
}

/// Members blocked by the session, in `welcome` (F335).
pub type BlockedIds = BoundedList<BlockedIdsRule>;

/// Rule of [`BlockedUsers`]: at most 100, each member once.
#[derive(Debug)]
pub enum BlockedUsersRule {}
impl ListRule for BlockedUsersRule {
    type Item = BlockedUser;
    const FIELD: &'static str = "users";
    const MIN: usize = 0;
    const MAX: usize = MAX_BLOCKED;
    fn check(items: &[BlockedUser]) -> Result<(), ValidationError> {
        unique_by(items, |user| user.user_id, Self::FIELD)
    }
}

/// Answer of `fetch_blocked`, sorted by nickname by the server (not
/// checked on reading).
pub type BlockedUsers = BoundedList<BlockedUsersRule>;

/// Rule of [`MemberMatches`]: at most 25, each member once.
#[derive(Debug)]
pub enum MemberMatchesRule {}
impl ListRule for MemberMatchesRule {
    type Item = MemberMatch;
    const FIELD: &'static str = "members";
    const MIN: usize = 0;
    const MAX: usize = MEMBER_SEARCH_SIZE;
    fn check(items: &[MemberMatch]) -> Result<(), ValidationError> {
        unique_by(items, |member| member.user_id, Self::FIELD)
    }
}

/// Answer of `search_members`, sorted by nickname by the server (not
/// checked on reading).
pub type MemberMatches = BoundedList<MemberMatchesRule>;

/// Rule of [`DirectPeers`]: at most 200, each member once, by decreasing
/// number of messages.
#[derive(Debug)]
pub enum DirectPeersRule {}
impl ListRule for DirectPeersRule {
    type Item = DirectPeer;
    const FIELD: &'static str = "direct_peers";
    const MIN: usize = 0;
    const MAX: usize = MAX_DIRECT_PEERS;
    fn check(items: &[DirectPeer]) -> Result<(), ValidationError> {
        unique_by(items, |peer| peer.user_id, Self::FIELD)?;
        ordered_by(
            items,
            |first, second| first.messages >= second.messages,
            Self::FIELD,
        )
    }
}

/// Members with whom the session has the most direct messages, in
/// `welcome` (F373).
pub type DirectPeers = BoundedList<DirectPeersRule>;
