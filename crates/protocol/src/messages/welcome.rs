//! Fields of `welcome`: what a session learns once authenticated.

use serde::{Deserialize, Serialize};

use crate::types::direct_members::{BlockedIds, DirectPolicy};
use crate::types::ids::UserId;
use crate::types::model::ServerSnapshot;
use crate::types::text::Nickname;
use crate::types::token::FileToken;

/// `welcome`: authentication succeeded; identity and full state of the
/// server, with the roles and the rights of the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Identifier assigned to the identity.
    pub user_id: UserId,
    /// Nickname of the identity on this server, which the client keeps in
    /// place of its own (F279).
    pub nickname: Nickname,
    /// State of the server.
    pub server: ServerSnapshot,
    /// Token of the HTTP file requests of this session (F230).
    pub file_token: FileToken,
    /// Does the identity accept direct messages (F339)?
    pub direct_policy: DirectPolicy,
    /// Members the identity blocked, by increasing identifier (F335).
    pub blocked: BlockedIds,
}
