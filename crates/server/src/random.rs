//! Tirages aléatoires cryptographiques (défis, jeton admin).

use disvoice_protocol::{ADMIN_TOKEN_BYTES, AdminToken, CHALLENGE_BYTES, Challenge};

/// Le générateur aléatoire du système est indisponible.
#[derive(Debug, thiserror::Error)]
#[error("générateur aléatoire du système indisponible : {0}")]
pub struct RandomError(String);

fn random_bytes<const N: usize>() -> Result<[u8; N], RandomError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|error| RandomError(error.to_string()))?;
    Ok(bytes)
}

/// Nouveau défi d'authentification.
pub(crate) fn challenge() -> Result<Challenge, RandomError> {
    random_bytes::<CHALLENGE_BYTES>().map(Challenge::from_bytes)
}

/// Nouveau jeton admin (F42).
pub(crate) fn admin_token() -> Result<AdminToken, RandomError> {
    random_bytes::<ADMIN_TOKEN_BYTES>().map(AdminToken::from_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_differ() {
        assert_ne!(challenge().unwrap(), challenge().unwrap());
        assert_ne!(admin_token().unwrap(), admin_token().unwrap());
    }
}
