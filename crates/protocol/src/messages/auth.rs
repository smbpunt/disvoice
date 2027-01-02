//! `auth`, the first message of the client (F02, F04).

use serde::{Deserialize, Serialize};

use crate::types::binary::{PublicKey, Signature};
use crate::types::profile::Status;
use crate::types::text::{Nickname, ServerPassword};

/// `auth`: who connects, and the proof that they hold their identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthRequest {
    /// Protocol version of the client.
    pub protocol_version: u32,
    /// Public key of the identity (F02).
    pub public_key: PublicKey,
    /// Requested nickname (unique on the server, F04): only used at
    /// the first connection of the identity (F279).
    pub nickname: Nickname,
    /// Server password; `null` or absent for a public server.
    #[serde(default)]
    pub password: Option<ServerPassword>,
    /// Ed25519 signature of [`auth_payload`](crate::auth_payload).
    pub signature: Signature,
    /// Status of the session from its opening (F287).
    pub status: Status,
}
