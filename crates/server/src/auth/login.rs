//! Login of an identity: unique nickname (F04), ban by key
//! (F41), creation of the user at their first visit and role, read from
//! the list of admin keys (F76).

use disvoice_protocol::{BanExpiry, Nickname, NicknameKey, PublicKey, Role, Timestamp, UserId};

use crate::rights::HistoryFloor;
use crate::storage::StoreError;

/// User as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UserRecord {
    /// Identifier.
    pub(crate) id: UserId,
    /// Public key of the identity.
    pub(crate) public_key: PublicKey,
    /// Last nickname used.
    pub(crate) nickname: Nickname,
    /// Last existing message at their creation (F54, F56).
    pub(crate) history_floor: HistoryFloor,
}

/// User lookup.
pub(crate) trait UserLookup {
    /// User of this identity.
    fn user_by_key(&self, key: &PublicKey) -> Result<Option<UserRecord>, StoreError>;
    /// User who carries this nickname (case-insensitive).
    fn user_by_nickname(&self, key: &NicknameKey) -> Result<Option<UserRecord>, StoreError>;
}

/// Writing of users.
pub(crate) trait UserWriter {
    /// Creates the user of a new identity, with the last existing message
    /// as history floor.
    fn create_user(
        &mut self,
        key: &PublicKey,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<UserRecord, StoreError>;
    /// Notes a connection: current nickname and date of visit.
    fn record_login(
        &mut self,
        user: UserId,
        nickname: &Nickname,
        now: Timestamp,
    ) -> Result<(), StoreError>;
}

/// Reading of bans, by public key: an identity never seen
/// can be banned.
pub(crate) trait BanLookup {
    /// Ban recorded for this identity, active or expired.
    fn ban_of(&self, key: &PublicKey) -> Result<Option<BanExpiry>, StoreError>;
}

/// Reading of the role, which comes from the list of admin keys: a key can
/// appear there before the first login of its identity.
pub(crate) trait RoleLookup {
    /// Role of this identity.
    fn role_of_key(&self, key: &PublicKey) -> Result<Role, StoreError>;
}

/// Login request, signature and password already verified.
#[derive(Debug, Clone)]
pub(crate) struct LoginRequest {
    /// Authenticated identity.
    pub(crate) public_key: PublicKey,
    /// Requested nickname.
    pub(crate) nickname: Nickname,
    /// Time of the request.
    pub(crate) now: Timestamp,
}

/// Connected user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoggedIn {
    /// Identifier.
    pub(crate) user_id: UserId,
    /// Nickname of the session.
    pub(crate) nickname: Nickname,
    /// Role, according to the admin keys.
    pub(crate) role: Role,
    /// History floor.
    pub(crate) history_floor: HistoryFloor,
}

/// Connection refusal.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LoginError {
    /// Nickname already linked to another identity.
    #[error("nickname already taken")]
    NicknameTaken,
    /// Banned identity.
    #[error("identity banned")]
    Banned(BanExpiry),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Is the nickname available for this identity? (F04)
pub(crate) fn nickname_available(owner: Option<&PublicKey>, requester: &PublicKey) -> bool {
    owner.is_none_or(|owner| owner == requester)
}

/// Logs in an identity: checks nickname and ban (by key, even
/// for an identity never seen), creates or updates the user, reads their
/// role. To be run in one go on the database thread.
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

    /// An identity banned before its first login is refused, without
    /// a user being created for it.
    #[test]
    fn never_seen_key_can_be_banned() {
        let mut store = MemoryStore::default();
        let key = PublicKey::from_bytes([7; 32]);
        store.ban(key, BanExpiry::Permanent);
        let error = login(&mut store, &request(7, "inconnu")).unwrap_err();
        assert!(matches!(error, LoginError::Banned(BanExpiry::Permanent)));
        assert_eq!(store.user_by_key(&key).unwrap(), None);
    }

    /// The role comes from the admin keys, including for a key declared before
    /// the first login of its identity.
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
