//! Profile operations on the storage, to be run in one go on the database
//! thread. The traits are defined here, on the consumer side.

use disvoice_protocol::{ErrorCode, MemberCount, Nickname, Standing, Timestamp, UserId};

use crate::auth::login::{UserLookup, nickname_available};
use crate::moderation::UserDirectory;
use crate::net::internal;
use crate::provisioning::Atomic;
use crate::rights::PartDisabled;
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// Number of members of the server (F314).
pub(crate) trait MemberCounter {
    /// Identities that connected at least once, banned ones included.
    fn member_count(&self) -> Result<MemberCount, StoreError>;
}

/// What the profile of a member says about their activity (F307).
pub(crate) trait MemberStats {
    /// First connection of this known user to the server.
    fn member_since(&self, user: UserId) -> Result<Timestamp, StoreError>;
    /// Messages of this user still present, all channels included; read
    /// through the index of the authors, never by a scan of all messages.
    fn message_count(&self, user: UserId) -> Result<MemberCount, StoreError>;
}

/// Writing of the nickname.
pub(crate) trait NicknameWriter {
    /// Gives this known user a nickname, already checked free (F278).
    fn set_nickname(&mut self, user: UserId, nickname: &Nickname) -> Result<(), StoreError>;
}

/// Refusal of a profile operation.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProfileError {
    /// Unknown user.
    #[error("unknown user")]
    NotFound,
    /// Nickname linked to another identity (F04).
    #[error("nickname already taken")]
    NicknameTaken,
    /// Part of the profile disabled by the server (F312).
    #[error(transparent)]
    PartDisabled(#[from] PartDisabled),
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<ProfileError> for ErrorCode {
    fn from(error: ProfileError) -> Self {
        match error {
            ProfileError::NotFound => ErrorCode::NotFound,
            ProfileError::NicknameTaken => ErrorCode::NicknameTaken,
            ProfileError::PartDisabled(disabled) => disabled.into(),
            ProfileError::Store(error) => internal(error),
        }
    }
}

/// Result of an accepted rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Renamed {
    /// The user already carried exactly this nickname: nothing to tell.
    Same,
    /// The nickname changed, its case at least.
    Changed,
}

/// Gives `target` this nickname (F278, F283), the right already checked:
/// the existence of the target, then the uniqueness, checked and written in
/// the same transaction (two simultaneous requests for one nickname accept
/// only one). Its own nickname, in another case, is accepted (N6).
pub(crate) fn rename<S>(
    store: &mut S,
    target: UserId,
    nickname: &Nickname,
) -> Result<Renamed, ProfileError>
where
    S: UserDirectory + UserLookup + NicknameWriter + Atomic,
{
    store.atomically(|store| {
        let user = store.user_by_id(target)?.ok_or(ProfileError::NotFound)?;
        if user.nickname == *nickname {
            return Ok(Renamed::Same);
        }
        let owner = store.user_by_nickname(&nickname.key())?;
        let owner = owner.as_ref().map(|owner| &owner.public_key);
        if !nickname_available(owner, &user.public_key) {
            return Err(ProfileError::NicknameTaken);
        }
        store.set_nickname(target, nickname)?;
        Ok(Renamed::Changed)
    })
}

/// What the database knows of the profile of a member (F307).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredProfile {
    /// Current nickname.
    pub(crate) nickname: Nickname,
    /// Their roles, and what protects them.
    pub(crate) standing: Standing,
    /// First connection.
    pub(crate) member_since: Timestamp,
    /// Messages still present.
    pub(crate) message_count: MemberCount,
}

/// Profile of a known user, connected or not, banned or not (F277).
pub(crate) fn read_profile<S>(store: &S, user: UserId) -> Result<StoredProfile, ProfileError>
where
    S: UserDirectory + RolesReader + MemberStats,
{
    let record = store.user_by_id(user)?.ok_or(ProfileError::NotFound)?;
    let standing = store.roles_now()?.standing_of(user);
    Ok(StoredProfile {
        nickname: record.nickname,
        standing: standing.ok_or(ProfileError::NotFound)?,
        member_since: store.member_since(user)?,
        message_count: store.message_count(user)?,
    })
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Protection, PublicKey};

    use super::*;
    use crate::auth::login::UserWriter;
    use crate::storage::memory::MemoryStore;

    fn nickname(text: &str) -> Nickname {
        Nickname::new(text).unwrap()
    }

    fn store_with(names: &[&str]) -> (MemoryStore, Vec<UserId>) {
        let mut store = MemoryStore::default();
        let ids = (1_u8..)
            .zip(names)
            .map(|(byte, name)| {
                let key = PublicKey::from_bytes([byte; 32]);
                let created = store.create_user(&key, &nickname(name), Timestamp(10));
                created.unwrap().id
            })
            .collect();
        (store, ids)
    }

    #[test]
    fn a_free_nickname_is_taken_and_the_old_one_freed() {
        let (mut store, ids) = store_with(&["alice", "bob"]);
        let renamed = rename(&mut store, ids[0], &nickname("alicia")).unwrap();
        assert_eq!(renamed, Renamed::Changed);
        let renamed = rename(&mut store, ids[1], &nickname("Alice")).unwrap();
        assert_eq!(renamed, Renamed::Changed);
        let bob = store.user_by_id(ids[1]).unwrap().unwrap();
        assert_eq!(bob.nickname.as_str(), "Alice");
    }

    #[test]
    fn a_nickname_of_another_is_refused_whatever_its_case() {
        let (mut store, ids) = store_with(&["alice", "bob"]);
        let refused = rename(&mut store, ids[0], &nickname("BOB")).unwrap_err();
        assert!(matches!(refused, ProfileError::NicknameTaken));
        let alice = store.user_by_id(ids[0]).unwrap().unwrap();
        assert_eq!(alice.nickname.as_str(), "alice");
    }

    #[test]
    fn its_own_nickname_is_accepted() {
        let (mut store, ids) = store_with(&["alice"]);
        let same = rename(&mut store, ids[0], &nickname("alice")).unwrap();
        assert_eq!(same, Renamed::Same);
        let case = rename(&mut store, ids[0], &nickname("ALICE")).unwrap();
        assert_eq!(case, Renamed::Changed);
    }

    #[test]
    fn an_unknown_user_is_not_found() {
        let (mut store, _) = store_with(&["alice"]);
        let unknown = UserId::new(99).unwrap();
        let refused = rename(&mut store, unknown, &nickname("zoé")).unwrap_err();
        assert!(matches!(refused, ProfileError::NotFound));
        let refused = read_profile(&store, unknown).unwrap_err();
        assert!(matches!(refused, ProfileError::NotFound));
    }

    #[test]
    fn the_profile_gives_role_arrival_and_count() {
        let (mut store, ids) = store_with(&["alice", "bob"]);
        store.declare_admin(PublicKey::from_bytes([2; 32]));
        let alice = read_profile(&store, ids[0]).unwrap();
        assert_eq!(alice.nickname.as_str(), "alice");
        assert!(!alice.standing.has(Protection::Admin));
        assert_eq!(alice.member_since, Timestamp(10));
        assert_eq!(alice.message_count.get(), 0);
        let bob = read_profile(&store, ids[1]).unwrap();
        assert!(bob.standing.has(Protection::Admin));
        assert_eq!(store.member_count().unwrap().get(), 2);
    }
}
