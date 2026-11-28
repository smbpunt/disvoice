//! Connexion d'une identité : pseudo unique (F04), bannissement par clé
//! (F41), création de l'utilisateur à sa première visite et rôle, lu dans
//! la liste des clés admins (F76).

use disvoice_protocol::{BanExpiry, Nickname, NicknameKey, PublicKey, Role, Timestamp, UserId};

use crate::rights::HistoryFloor;
use crate::storage::StoreError;

/// Utilisateur tel que stocké.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserRecord {
    /// Identifiant.
    pub(crate) id: UserId,
    /// Clé publique de l'identité.
    pub(crate) public_key: PublicKey,
    /// Dernier pseudo utilisé.
    pub(crate) nickname: Nickname,
    /// Dernier message existant à sa création (F54, F56).
    pub(crate) history_floor: HistoryFloor,
}

/// Recherche d'utilisateurs.
pub(crate) trait UserLookup {
    /// Utilisateur de cette identité.
    fn user_by_key(&self, key: &PublicKey) -> Result<Option<UserRecord>, StoreError>;
    /// Utilisateur qui porte ce pseudo (sans tenir compte de la casse).
    fn user_by_nickname(&self, key: &NicknameKey) -> Result<Option<UserRecord>, StoreError>;
}

/// Écriture des utilisateurs.
pub(crate) trait UserWriter {
    /// Crée l'utilisateur d'une nouvelle identité, avec pour plancher
    /// d'historique le dernier message existant.
    fn create_user(
        &mut self,
        key: &PublicKey,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<UserRecord, StoreError>;
    /// Note une connexion : pseudo courant et date de passage.
    fn record_login(
        &mut self,
        user: UserId,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<(), StoreError>;
}

/// Lecture des bannissements, par clé publique : une identité jamais vue
/// peut être bannie.
pub(crate) trait BanLookup {
    /// Bannissement enregistré pour cette identité, actif ou expiré.
    fn ban_of(&self, key: &PublicKey) -> Result<Option<BanExpiry>, StoreError>;
}

/// Lecture du rôle, qui vient de la liste des clés admins : une clé peut y
/// figurer avant la première connexion de son identité.
pub(crate) trait RoleLookup {
    /// Rôle de cette identité.
    fn role_of_key(&self, key: &PublicKey) -> Result<Role, StoreError>;
}

/// Demande de connexion, signature et mot de passe déjà vérifiés.
#[derive(Debug, Clone)]
pub(crate) struct LoginRequest {
    /// Identité authentifiée.
    pub(crate) public_key: PublicKey,
    /// Pseudo demandé.
    pub(crate) nickname: Nickname,
    /// Heure de la demande.
    pub(crate) now: Timestamp,
}

/// Utilisateur connecté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoggedIn {
    /// Identifiant.
    pub(crate) user_id: UserId,
    /// Pseudo de la session.
    pub(crate) nickname: Nickname,
    /// Rôle, d'après les clés admins.
    pub(crate) role: Role,
    /// Plancher d'historique.
    pub(crate) history_floor: HistoryFloor,
}

/// Refus de connexion.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoginError {
    /// Pseudo déjà lié à une autre identité.
    #[error("pseudo déjà pris")]
    NicknameTaken,
    /// Identité bannie.
    #[error("identité bannie")]
    Banned(BanExpiry),
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Le pseudo est-il disponible pour cette identité ? (F04)
pub(crate) fn nickname_available(owner: Option<&PublicKey>, requester: &PublicKey) -> bool {
    owner.is_none_or(|owner| owner == requester)
}

/// Connecte une identité : vérifie pseudo et bannissement (par clé, même
/// pour une identité jamais vue), crée ou met à jour l'utilisateur, lit son
/// rôle. À exécuter d'un bloc dans le thread de la base.
pub(crate) fn login<S>(store: &mut S, request: &LoginRequest) -> Result<LoggedIn, LoginError>
where
    S: UserLookup + UserWriter + BanLookup + RoleLookup,
{
    let owner = store.user_by_nickname(&request.nickname.key())?;
    if !nickname_available(
        owner.as_ref().map(|user| &user.public_key),
        &request.public_key,
    ) {
        return Err(LoginError::NicknameTaken);
    }
    if let Some(expiry) = store.ban_of(&request.public_key)?
        && expiry.is_active_at(request.now)
    {
        return Err(LoginError::Banned(expiry));
    }
    let user = match store.user_by_key(&request.public_key)? {
        Some(user) => {
            store.record_login(user.id, &request.nickname, request.now)?;
            user
        }
        None => store.create_user(&request.public_key, &request.nickname, request.now)?,
    };
    Ok(LoggedIn {
        user_id: user.id,
        nickname: request.nickname.clone(),
        role: store.role_of_key(&request.public_key)?,
        history_floor: user.history_floor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::memory::MemoryStore;

    fn request(key: u8, nickname: &str) -> LoginRequest {
        LoginRequest {
            public_key: PublicKey::from_bytes([key; 32]),
            nickname: Nickname::new(nickname).unwrap(),
            now: Timestamp(1_000),
        }
    }

    #[test]
    fn first_login_creates_member() {
        let mut store = MemoryStore::default();
        let logged = login(&mut store, &request(1, "alice")).unwrap();
        assert_eq!(logged.role, Role::Member);
        let again = login(&mut store, &request(1, "alice")).unwrap();
        assert_eq!(again.user_id, logged.user_id);
    }

    #[test]
    fn nickname_of_another_identity_is_refused() {
        let mut store = MemoryStore::default();
        login(&mut store, &request(1, "alice")).unwrap();
        let error = login(&mut store, &request(2, "ALICE")).unwrap_err();
        assert!(matches!(error, LoginError::NicknameTaken));
    }

    #[test]
    fn identity_can_change_nickname_and_free_the_old_one() {
        let mut store = MemoryStore::default();
        login(&mut store, &request(1, "alice")).unwrap();
        let renamed = login(&mut store, &request(1, "alicia")).unwrap();
        assert_eq!(renamed.nickname.as_str(), "alicia");
        assert!(login(&mut store, &request(2, "alice")).is_ok());
    }

    #[test]
    fn active_ban_refuses_and_expired_ban_allows() {
        let mut store = MemoryStore::default();
        login(&mut store, &request(1, "alice")).unwrap();
        let expiry = BanExpiry::Until {
            at: Timestamp(5_000),
        };
        store.ban(PublicKey::from_bytes([1; 32]), expiry);
        let error = login(&mut store, &request(1, "alice")).unwrap_err();
        assert!(matches!(error, LoginError::Banned(found) if found == expiry));
        let later = LoginRequest {
            now: Timestamp(5_000),
            ..request(1, "alice")
        };
        assert!(login(&mut store, &later).is_ok());
    }

    /// Une identité bannie avant sa première connexion est refusée, sans
    /// qu'un utilisateur soit créé pour elle.
    #[test]
    fn never_seen_key_can_be_banned() {
        let mut store = MemoryStore::default();
        let key = PublicKey::from_bytes([7; 32]);
        store.ban(key, BanExpiry::Permanent);
        let error = login(&mut store, &request(7, "inconnu")).unwrap_err();
        assert!(matches!(error, LoginError::Banned(BanExpiry::Permanent)));
        assert_eq!(store.user_by_key(&key).unwrap(), None);
    }

    /// Le rôle vient des clés admins, y compris pour une clé déclarée avant
    /// la première connexion de son identité.
    #[test]
    fn role_comes_from_admin_keys() {
        let mut store = MemoryStore::default();
        store.declare_admin(PublicKey::from_bytes([1; 32]));
        let alice = login(&mut store, &request(1, "alice")).unwrap();
        assert_eq!(alice.role, Role::Admin);
        let bob = login(&mut store, &request(2, "bob")).unwrap();
        assert_eq!(bob.role, Role::Member);
    }
}
