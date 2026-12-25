//! Server password hashed with Argon2.
//!
//! Hashing and verification cost tens of milliseconds of computation and
//! 19 MiB of memory each: a running server goes through `PasswordWork`.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use disvoice_protocol::{ServerAccess, ServerPassword};

/// Hashed password, in PHC format (`$argon2id$…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PasswordDigest(String);

impl PasswordDigest {
    /// Takes a hash read from the database, after checking its format.
    pub(crate) fn parse(text: String) -> Result<Self, PasswordError> {
        PasswordHash::new(&text).map_err(|error| PasswordError(error.to_string()))?;
        Ok(Self(text))
    }

    /// PHC text to store.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Failure of the Argon2 computation (parameters or random generator).
#[derive(Debug, thiserror::Error)]
#[error("password hashing impossible: {0}")]
pub(crate) struct PasswordError(String);

/// Result of the check of the password provided at login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordCheck {
    /// Access granted.
    Granted,
    /// Protected server, no password provided (F66).
    Missing,
    /// Wrong password.
    Wrong,
}

/// Hashes a password with a random salt.
pub(crate) fn hash(password: &ServerPassword) -> Result<PasswordDigest, PasswordError> {
    Argon2::default()
        .hash_password(password.as_str().as_bytes())
        .map(|hash| PasswordDigest(hash.to_string()))
        .map_err(|error| PasswordError(error.to_string()))
}

/// Checks the provided password against the server hash.
pub(crate) fn check(
    digest: Option<&PasswordDigest>,
    given: Option<&ServerPassword>,
) -> PasswordCheck {
    let Some(digest) = digest else {
        return PasswordCheck::Granted;
    };
    let Some(given) = given else {
        return PasswordCheck::Missing;
    };
    let verified = PasswordHash::new(digest.as_str()).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(given.as_str().as_bytes(), &hash)
            .is_ok()
    });
    if verified {
        PasswordCheck::Granted
    } else {
        PasswordCheck::Wrong
    }
}

/// Access announced to clients depending on the presence of a password.
pub(crate) fn access(digest: Option<&PasswordDigest>) -> ServerAccess {
    match digest {
        Some(_) => ServerAccess::PasswordProtected,
        None => ServerAccess::Public,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password(text: &str) -> ServerPassword {
        ServerPassword::new(text).unwrap()
    }

    #[test]
    fn public_server_grants_everyone() {
        assert_eq!(check(None, None), PasswordCheck::Granted);
        assert_eq!(check(None, Some(&password("x"))), PasswordCheck::Granted);
        assert_eq!(access(None), ServerAccess::Public);
    }

    #[test]
    fn protected_server_checks_password() {
        let digest = hash(&password("secret")).unwrap();
        assert!(digest.as_str().starts_with("$argon2id$"));
        assert_eq!(access(Some(&digest)), ServerAccess::PasswordProtected);
        assert_eq!(
            check(Some(&digest), Some(&password("secret"))),
            PasswordCheck::Granted
        );
        assert_eq!(
            check(Some(&digest), Some(&password("Secret"))),
            PasswordCheck::Wrong
        );
        assert_eq!(check(Some(&digest), None), PasswordCheck::Missing);
    }

    #[test]
    fn digest_parse_rejects_garbage() {
        assert!(PasswordDigest::parse("pas un haché".into()).is_err());
        let digest = hash(&password("secret")).unwrap();
        assert_eq!(
            PasswordDigest::parse(digest.as_str().into()).unwrap(),
            digest
        );
    }
}
