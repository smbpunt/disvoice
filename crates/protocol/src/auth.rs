//! Content signed during authentication.

use crate::types::binary::Challenge;

/// Domain-separation prefix: the authentication signature cannot be reused
/// for anything else.
pub const AUTH_DOMAIN: &[u8] = b"disvoice-auth-v1:";

/// Bytes the client signs with its Ed25519 key to answer the challenge:
/// `AUTH_DOMAIN` followed by the raw bytes of the challenge.
pub fn auth_payload(challenge: &Challenge) -> Vec<u8> {
    let mut payload = Vec::with_capacity(AUTH_DOMAIN.len() + challenge.as_bytes().len());
    payload.extend_from_slice(AUTH_DOMAIN);
    payload.extend_from_slice(challenge.as_bytes());
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_is_domain_then_challenge() {
        let challenge = Challenge::from_bytes([7; 32]);
        let payload = auth_payload(&challenge);
        assert!(payload.starts_with(AUTH_DOMAIN));
        assert_eq!(&payload[AUTH_DOMAIN.len()..], &[7; 32]);
    }
}
