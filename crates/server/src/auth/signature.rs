//! Verification of the challenge signature (Ed25519 identity).

use disvoice_protocol::{Challenge, PublicKey, Signature, auth_payload};
use ed25519_dalek::VerifyingKey;

/// Invalid signature or invalid public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid challenge signature")]
pub(crate) struct BadSignature;

/// Checks that `signature` is the one of this challenge, sent on a connection
/// that showed this `certificate` (F625), by the key `public_key`.
pub(crate) fn verify_challenge(
    public_key: &PublicKey,
    challenge: &Challenge,
    certificate: &[u8; 32],
    signature: &Signature,
) -> Result<(), BadSignature> {
    let key = VerifyingKey::from_bytes(public_key.as_bytes()).map_err(|_| BadSignature)?;
    let signature = ed25519_dalek::Signature::from_bytes(signature.as_bytes());
    key.verify_strict(&auth_payload(challenge, certificate), &signature)
        .map_err(|_| BadSignature)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const CERTIFICATE: [u8; 32] = [7; 32];

    fn signed(key: &SigningKey, challenge: &Challenge) -> Signature {
        Signature::from_bytes(key.sign(&auth_payload(challenge, &CERTIFICATE)).to_bytes())
    }

    #[test]
    fn accepts_valid_signature() {
        let key = SigningKey::from_bytes(&[9; 32]);
        let public = PublicKey::from_bytes(key.verifying_key().to_bytes());
        let challenge = Challenge::from_bytes([1; 32]);
        let signature = signed(&key, &challenge);
        assert!(verify_challenge(&public, &challenge, &CERTIFICATE, &signature).is_ok());
        // F625: the same answer, to a server with another certificate.
        assert_eq!(
            verify_challenge(&public, &challenge, &[8; 32], &signature),
            Err(BadSignature)
        );
    }

    #[test]
    fn rejects_other_challenge_or_key() {
        let key = SigningKey::from_bytes(&[9; 32]);
        let other = SigningKey::from_bytes(&[8; 32]);
        let public = PublicKey::from_bytes(key.verifying_key().to_bytes());
        let challenge = Challenge::from_bytes([1; 32]);
        let replayed = signed(&key, &Challenge::from_bytes([2; 32]));
        assert_eq!(
            verify_challenge(&public, &challenge, &CERTIFICATE, &replayed),
            Err(BadSignature)
        );
        let forged = signed(&other, &challenge);
        assert_eq!(
            verify_challenge(&public, &challenge, &CERTIFICATE, &forged),
            Err(BadSignature)
        );
    }
}
