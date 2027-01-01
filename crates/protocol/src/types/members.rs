//! Members of the server as the admins list them (F584 to F586): those who
//! are offline and the bans, by pages. A cursor is the value of the last row
//! received, never a rank: a row that leaves makes no other be skipped.

use std::cmp::{Ordering, Reverse};

use serde::{Deserialize, Serialize};

use crate::constants::MEMBER_PAGE_SIZE;
use crate::error::ValidationError;
use crate::types::avatar::AvatarId;
use crate::types::binary::PublicKey;
use crate::types::ids::{RoleId, UserId};
use crate::types::lists::{BoundedList, ListRule, ordered_by};
use crate::types::roles::Standing;
use crate::types::text::Nickname;
use crate::types::values::{BanExpiry, Timestamp};

/// Member that the requester does not see connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineMember {
    /// Member.
    pub user_id: UserId,
    /// Nickname.
    pub nickname: Nickname,
    /// Profile picture; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
    /// Their roles, and what protects them.
    #[serde(flatten)]
    pub standing: Standing,
    /// Last time they were seen connected (F586); `null`: not known.
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_seen: Option<Timestamp>,
}

impl OfflineMember {
    /// Place of this member in the list.
    pub fn cursor(&self) -> OfflineCursor {
        OfflineCursor {
            last_seen: self.last_seen,
            user_id: self.user_id,
        }
    }
}

/// Which members a list of the offline members holds (F615, F616). In JSON:
/// `{"kind":"everyone"}`, `{"kind":"visitors"}` or
/// `{"kind":"role","role_id":4}`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MemberFilter {
    /// All of them.
    #[default]
    Everyone,
    /// Those whom nobody gave a role.
    Visitors,
    /// Those who have this role.
    Role {
        /// Role.
        role_id: RoleId,
    },
}

/// Place in the list of the offline members. Their order is that of the
/// list: the last one gone first, then those without a date, by identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineCursor {
    /// `last_seen` of the last member received.
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_seen: Option<Timestamp>,
    /// That member.
    pub user_id: UserId,
}

impl Ord for OfflineCursor {
    fn cmp(&self, other: &Self) -> Ordering {
        // `None` is the smallest date: reversed, it comes last.
        let rank = |cursor: &Self| (Reverse(cursor.last_seen), cursor.user_id);
        rank(self).cmp(&rank(other))
    }
}

impl PartialOrd for OfflineCursor {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Rule for a page of offline members: 50 at most, each once, in the order
/// of the list.
#[derive(Debug)]
pub enum OfflineMembersRule {}
impl ListRule for OfflineMembersRule {
    type Item = OfflineMember;
    const FIELD: &'static str = "members";
    const MIN: usize = 0;
    const MAX: usize = MEMBER_PAGE_SIZE;
    fn check(items: &[OfflineMember]) -> Result<(), ValidationError> {
        ordered_by(items, |a, b| a.cursor() < b.cursor(), Self::FIELD)
    }
}

/// Page of offline members.
pub type OfflineMembers = BoundedList<OfflineMembersRule>;

/// Member behind a banned identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BannedMember {
    /// Member.
    pub user_id: UserId,
    /// Nickname, still reserved to them.
    pub nickname: Nickname,
    /// Profile picture; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
}

/// Active ban of an identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ban {
    /// Banned identity, the one `unban` asks for.
    pub public_key: PublicKey,
    /// Its member; `null`: it never came.
    #[serde(deserialize_with = "Option::deserialize")]
    pub member: Option<BannedMember>,
    /// Date of the ban.
    pub banned_at: Timestamp,
    /// End of the ban.
    pub expiry: BanExpiry,
}

impl Ban {
    /// Place of this ban in the list.
    pub fn cursor(&self) -> BanCursor {
        BanCursor {
            banned_at: self.banned_at,
            public_key: self.public_key,
        }
    }
}

/// Place in the list of the bans. Their order is that of the list: the most
/// recent first, by key when they have the same date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanCursor {
    /// `banned_at` of the last ban received.
    pub banned_at: Timestamp,
    /// Its identity.
    pub public_key: PublicKey,
}

impl Ord for BanCursor {
    fn cmp(&self, other: &Self) -> Ordering {
        let rank = |cursor: &Self| (Reverse(cursor.banned_at), *cursor.public_key.as_bytes());
        rank(self).cmp(&rank(other))
    }
}

impl PartialOrd for BanCursor {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Rule for a page of bans: 50 at most, each once, in the order of the list.
#[derive(Debug)]
pub enum BanPageRule {}
impl ListRule for BanPageRule {
    type Item = Ban;
    const FIELD: &'static str = "bans";
    const MIN: usize = 0;
    const MAX: usize = MEMBER_PAGE_SIZE;
    fn check(items: &[Ban]) -> Result<(), ValidationError> {
        ordered_by(items, |a, b| a.cursor() < b.cursor(), Self::FIELD)
    }
}

/// Page of bans.
pub type BanPage = BoundedList<BanPageRule>;
