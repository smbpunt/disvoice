//! Requests added by protocol 8: nickname, status, tagline, links,
//! profile picture and profile reading (F277 to F309).

use serde::{Deserialize, Serialize};

use crate::types::ids::{UploadId, UserId};
use crate::types::profile::{ProfileLink, ProfileLinks, Status, Tagline};
use crate::types::text::Nickname;

/// Request of protocol 8, tagged by the `type` field; carried by
/// `ClientMessage::Profile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProfileRequest {
    // --- Nickname (F278 to F283) ---
    /// Changes one's nickname, or another's for an admin.
    SetNickname {
        /// Targeted user.
        user_id: UserId,
        /// New nickname.
        nickname: Nickname,
    },

    // --- Status (F284 to F287) ---
    /// Changes the status of one's session.
    SetStatus {
        /// New status.
        status: Status,
    },

    // --- Tagline and links (F293 to F296) ---
    /// Changes or removes one's own tagline.
    SetTagline {
        /// New tagline; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        tagline: Option<Tagline>,
    },
    /// Replaces one's own list of links.
    SetLinks {
        /// New links, in this order.
        links: ProfileLinks,
    },
    /// Removes the tagline of a member (admins).
    ClearTagline {
        /// Targeted user.
        user_id: UserId,
    },
    /// Removes this link from a member (admins).
    RemoveLink {
        /// Targeted user.
        user_id: UserId,
        /// Removed link.
        link: ProfileLink,
    },

    // --- Profile picture (F297 to F303) ---
    /// Makes this upload of target `avatar` one's profile picture; the
    /// previous one is erased.
    SetAvatar {
        /// Complete upload.
        upload_id: UploadId,
    },
    /// Removes one's profile picture, or a member's for an admin.
    RemoveAvatar {
        /// Targeted user.
        user_id: UserId,
    },

    // --- Profile (F307) ---
    /// Requests the profile of a member known to the server, connected or
    /// not; answer `profile`.
    FetchProfile {
        /// Targeted user.
        user_id: UserId,
    },
}
