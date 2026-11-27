//! Contenu signé lors de l'authentification.

use crate::types::binary::Challenge;

/// Préfixe de séparation de domaine : la signature d'authentification ne peut
/// pas être réutilisée pour autre chose.
pub const AUTH_DOMAIN: &[u8] = b"disvoice-auth-v1:";

/// Octets que le client signe avec sa clé Ed25519 pour répondre au défi :
/// `AUTH_DOMAIN` suivi des octets bruts du défi.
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
