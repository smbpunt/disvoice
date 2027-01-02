//! Content signed during authentication, and protocol versions accepted.

use crate::constants::OLDEST_PROTOCOL_VERSION;
use crate::types::binary::Challenge;

/// Domain-separation prefix: the authentication signature cannot be reused
/// for anything else.
pub const AUTH_DOMAIN: &[u8] = b"disvoice-auth-v2:";

/// Bytes the client signs with its Ed25519 key to answer the challenge:
/// [`AUTH_DOMAIN`], the challenge, then the SHA-256 fingerprint of the
/// certificate that its TLS connection saw (F625). The server puts its own
/// fingerprint there: an answer given to another server, which would pass the
/// challenge of this one on, is refused.
pub fn auth_payload(challenge: &Challenge, certificate: &[u8; 32]) -> Vec<u8> {
    [AUTH_DOMAIN, challenge.as_bytes(), certificate].concat()
}

/// Is the other side recent enough? Each one only refuses what is under its
/// own minimum: a newer version decides by itself (F623). The same rule for a
/// server, a client and the music program.
pub const fn is_accepted_version(protocol_version: u32) -> bool {
    protocol_version >= OLDEST_PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PROTOCOL_VERSION;

    /// F625: each part is there, and changes the whole.
    #[test]
    fn payload_is_domain_then_challenge_then_certificate() {
        let payload = auth_payload(&Challenge::from_bytes([7; 32]), &[9; 32]);
        let expected = [b"disvoice-auth-v2:".as_slice(), &[7; 32], &[9; 32]].concat();
        assert_eq!(payload, expected);
    }

    /// F623: only what is under the minimum is refused.
    #[test]
    fn only_versions_under_the_minimum_are_refused() {
        assert!(!is_accepted_version(0));
        assert!(!is_accepted_version(OLDEST_PROTOCOL_VERSION - 1));
        assert!(is_accepted_version(OLDEST_PROTOCOL_VERSION));
        assert!(is_accepted_version(PROTOCOL_VERSION));
        assert!(is_accepted_version(PROTOCOL_VERSION + 1));
        assert!(is_accepted_version(u32::MAX));
    }
}
