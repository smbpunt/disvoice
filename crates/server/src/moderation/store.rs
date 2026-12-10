//! Moderation operations on the storage, to be run in one go on the
//! database thread. The traits are defined here, on the consumer side.
//!
//! Admins and bans are sorted by public key: one can declare an
//! admin or ban an identity that never connected.

use disvoice_protocol::{BanExpiry, PublicKey, Role, ServerMute, Timestamp, UserId};

use crate::auth::login::UserRecord;
use crate::storage::StoreError;

/// Lookup of a user by identifier.
pub(crate) trait UserDirectory {
    /// User, connected or not.
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError>;
}

/// List of admin keys.
pub(crate) trait AdminKeys {
    /// Admin keys, sorted by bytes: the order is stable from one read to
    /// the next (the configuration revision depends on it).
    fn admin_keys(&self) -> Result<Vec<PublicKey>, StoreError>;
    /// Adds an admin key; no effect if it is already there.
    fn add_admin_key(&mut self, key: &PublicKey, now: Timestamp) -> Result<(), StoreError>;
    /// Removes an admin key; no effect if it is not there.
    fn remove_admin_key(&mut self, key: &PublicKey) -> Result<(), StoreError>;
}

/// Ban to store (F41). The key can be that of an identity
/// never seen: it will be refused at its first connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanRecord {
    /// Banned identity, known or not.
    pub(crate) public_key: PublicKey,
    /// Admin author of the ban; `None` if not known.
    pub(crate) banned_by: Option<UserId>,
    /// Date of the ban.
    pub(crate) created_at: Timestamp,
    /// End of the ban.
    pub(crate) expiry: BanExpiry,
}

/// Ban as read from the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyBan {
    /// Banned identity.
    pub(crate) public_key: PublicKey,
    /// End of the ban.
    pub(crate) expiry: BanExpiry,
}

/// Writing of bans.
pub(crate) trait BanWriter {
    /// Stores a ban; replaces the previous one of this identity.
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError>;
    /// Lifts the ban of this identity; `false` if there was none.
    fn remove_ban(&mut self, key: &PublicKey) -> Result<bool, StoreError>;
}

/// List of bans.
pub(crate) trait BanList {
    /// Bans, active or expired, sorted by key: the order is stable
    /// from one read to the next (the configuration revision depends on it).
    fn bans(&self) -> Result<Vec<KeyBan>, StoreError>;
}

/// Mics muted by an admin, kept by public key (F109): neither a
/// reconnection nor a restart lifts them. Outside the mirror file.
pub(crate) trait MuteStore {
    /// Mutes or unmutes the mic of this identity; no effect if it already
    /// is.
    fn set_voice_mute(
        &mut self,
        key: &PublicKey,
        state: ServerMute,
        now: Timestamp,
    ) -> Result<(), StoreError>;
    /// Known users whose mic is muted.
    fn muted_users(&self) -> Result<Vec<UserId>, StoreError>;
}

/// Refusal of a moderation operation, or storage error.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ModerationError {
    /// Unknown user, or identity not banned.
    #[error("target not found")]
    NotFound,
    /// The operation would remove the last admin.
    #[error("last admin")]
    LastAdmin,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

fn require_user<S: UserDirectory>(store: &S, id: UserId) -> Result<UserRecord, ModerationError> {
    store.user_by_id(id)?.ok_or(ModerationError::NotFound)
}

/// Conditions of a ban requested by an admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanTerms {
    /// Admin author of the ban.
    pub(crate) banned_by: UserId,
    /// Date of the ban.
    pub(crate) created_at: Timestamp,
    /// End of the ban.
    pub(crate) expiry: BanExpiry,
}

/// Bans the identity of a known user, connected or not.
pub(crate) fn ban<S>(store: &mut S, user: UserId, terms: BanTerms) -> Result<(), ModerationError>
where
    S: UserDirectory + BanWriter,
{
    let record = require_user(store, user)?;
    store.record_ban(&BanRecord {
        public_key: record.public_key,
        banned_by: Some(terms.banned_by),
        created_at: terms.created_at,
        expiry: terms.expiry,
    })?;
    Ok(())
}

/// Lifts the ban of an identity; `NotFound` if it is not banned.
pub(crate) fn unban<S: BanWriter>(store: &mut S, key: &PublicKey) -> Result<(), ModerationError> {
    if store.remove_ban(key)? {
        Ok(())
    } else {
        Err(ModerationError::NotFound)
    }
}

/// Mutes or unmutes the mic of a known user, connected or not
/// (F108).
pub(crate) fn server_mute<S>(
    store: &mut S,
    user: UserId,
    state: ServerMute,
    now: Timestamp,
) -> Result<(), ModerationError>
where
    S: UserDirectory + MuteStore,
{
    let key = require_user(store, user)?.public_key;
    store.set_voice_mute(&key, state, now)?;
    Ok(())
}

/// Would removing `target` from the admins leave the server without admin?
pub(crate) fn removes_last_admin(admins: &[PublicKey], target: &PublicKey) -> bool {
    admins.len() == 1 && admins.contains(target)
}

/// Stores the role of a known user: their key enters the admins
/// or leaves them. Demoting the last admin is refused.
pub(crate) fn set_role<S>(
    store: &mut S,
    user: UserId,
    role: Role,
    now: Timestamp,
) -> Result<(), ModerationError>
where
    S: UserDirectory + AdminKeys,
{
    let key = require_user(store, user)?.public_key;
    match role {
        Role::Admin => store.add_admin_key(&key, now)?,
        Role::Member => {
            if removes_last_admin(&store.admin_keys()?, &key) {
                return Err(ModerationError::LastAdmin);
            }
            store.remove_admin_key(&key)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
