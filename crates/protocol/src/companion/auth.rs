//! Proof of the key of the music program.

use serde::{Deserialize, Serialize};

use crate::companion::values::CompanionVersion;
use crate::types::binary::{Challenge, PublicKey, Signature};

/// Domain-separation prefix: a signature made for this connection is worth
/// nothing for that of a member, and the reverse.
pub const COMPANION_AUTH_DOMAIN: &[u8] = b"disvoice-music-auth-v1:";

/// `auth`: who connects, and the proof that it holds the key declared by the
/// admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionAuth {
    /// Protocol version of the program: the server
    /// checks the signature with it, and refuses it only under its minimum
    /// (F623).
    pub protocol_version: u32,
    /// Ed25519 public key of the program.
    pub public_key: PublicKey,
    /// Signature of [`companion_auth_payload`].
    pub signature: Signature,
    /// Version of the program, for the admin (F546).
    pub version: CompanionVersion,
}

/// Bytes the program signs: [`COMPANION_AUTH_DOMAIN`], the challenge, the
/// SHA-256 fingerprint of the TLS certificate it saw, the protocol version
/// (4 bytes, big-endian), then its own version. The server puts its own
/// fingerprint there: an intercepted connection is refused. The only part of
/// variable length comes last, so two contents never give the same bytes.
pub fn companion_auth_payload(
    challenge: &Challenge,
    certificate: &[u8; 32],
    protocol_version: u32,
    version: &CompanionVersion,
) -> Vec<u8> {
    [
        COMPANION_AUTH_DOMAIN,
        challenge.as_bytes(),
        certificate,
        &protocol_version.to_be_bytes(),
        version.as_str().as_bytes(),
    ]
    .concat()
}
