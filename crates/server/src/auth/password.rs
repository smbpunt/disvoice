//! Mot de passe serveur haché avec Argon2.
//!
//! Le hachage et la vérification coûtent des dizaines de millisecondes de
//! calcul : les appelants asynchrones passent par `spawn_blocking`.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use disvoice_protocol::{ServerAccess, ServerPassword};

/// Mot de passe haché, au format PHC (`$argon2id$…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PasswordDigest(String);

impl PasswordDigest {
    /// Reprend un haché lu en base, après contrôle de son format.
    pub(crate) fn parse(text: String) -> Result<Self, PasswordError> {
        PasswordHash::new(&text).map_err(|error| PasswordError(error.to_string()))?;
        Ok(Self(text))
    }

    /// Texte PHC à stocker.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Échec du calcul Argon2 (paramètres ou générateur aléatoire).
#[derive(Debug, thiserror::Error)]
#[error("hachage du mot de passe impossible : {0}")]
pub(crate) struct PasswordError(String);

/// Résultat du contrôle du mot de passe fourni à la connexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordCheck {
    /// Accès accordé.
    Granted,
    /// Serveur protégé, aucun mot de passe fourni (F66).
    Missing,
    /// Mot de passe faux.
    Wrong,
}

/// Hache un mot de passe avec un sel aléatoire.
pub(crate) fn hash(password: &ServerPassword) -> Result<PasswordDigest, PasswordError> {
    Argon2::default()
        .hash_password(password.as_str().as_bytes())
        .map(|hash| PasswordDigest(hash.to_string()))
        .map_err(|error| PasswordError(error.to_string()))
}

/// Contrôle le mot de passe fourni contre le haché du serveur.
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

/// Accès annoncé aux clients selon la présence d'un mot de passe.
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
