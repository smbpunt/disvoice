//! Messages of the server added by protocol 8: nickname, status, profile,
//! profile picture and server counters (F277 to F314).

use serde::{Deserialize, Serialize};

use crate::types::avatar::AvatarId;
use crate::types::ids::UserId;
use crate::types::profile::{MemberCount, Profile, ProfileFeatures, ProfileModeration, Status};
use crate::types::text::Nickname;
use crate::types::values::RequestId;

/// Message of protocol 8, tagged by the `type` field; carried by
/// `ServerMessage::Profile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProfileEvent {
    /// A member's nickname changed, sent to those who know them
    /// (F602), whether the member is connected, offline or invisible (F278,
    /// F280).
    NicknameChanged {
        /// Member.
        user_id: UserId,
        /// New nickname.
        nickname: Nickname,
    },
    /// The status shown of a visible member changed, sent to the others who
    /// see their presence (F602); never `invisible` (F285).
    StatusChanged {
        /// Member.
        user_id: UserId,
        /// New status shown.
        status: Status,
    },
    /// The tagline or the links of a member changed, sent to those who
    /// may read them (F293, F294, F602).
    ProfileChanged {
        /// Member.
        user_id: UserId,
    },
    /// An admin just touched my profile, to the target only (F283, F296,
    /// F302).
    ProfileModerated {
        /// What the admin did.
        action: ProfileModeration,
    },
    /// A member's profile picture changed, sent to those who see it
    /// (F298, F302, F602).
    AvatarChanged {
        /// Member.
        user_id: UserId,
        /// New picture; `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        avatar: Option<AvatarId>,
    },
    /// Profile of a member, in answer to `fetch_profile`, to the requester
    /// only (F307).
    Profile {
        /// Answered request.
        request_id: RequestId,
        /// Profile.
        profile: Profile,
    },
    /// The parts of the profile enabled by the server changed, sent to
    /// everyone (F312).
    ProfileFeaturesChanged {
        /// New parts.
        features: ProfileFeatures,
    },
    /// The number of members changed, sent to those who see the members
    /// (F314, F602).
    MemberCountChanged {
        /// New number.
        count: MemberCount,
    },
}
