//! Opérations de modération sur le stockage, à exécuter d'un bloc dans le
//! thread de la base. Les traits sont définis ici, côté consommateur.

use disvoice_protocol::{BanExpiry, PublicKey, Role, Timestamp, UserId};

use crate::auth::login::UserRecord;
use crate::storage::StoreError;

/// Recherche d'un utilisateur par identifiant.
pub(crate) trait UserDirectory {
    /// Utilisateur, connecté ou non.
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError>;
}

/// Écriture du rôle enregistré.
pub(crate) trait RoleWriter {
    /// Enregistre le rôle d'un utilisateur.
    fn set_role(&mut self, user: UserId, role: Role) -> Result<(), StoreError>;
}

/// Bannissement à enregistrer (F41).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanRecord {
    /// Identité bannie.
    pub(crate) user_id: UserId,
    /// Admin auteur du bannissement.
    pub(crate) banned_by: UserId,
    /// Date du bannissement.
    pub(crate) created_at: Timestamp,
    /// Fin du bannissement.
    pub(crate) expiry: BanExpiry,
}

/// Écriture des bannissements.
pub(crate) trait BanWriter {
    /// Enregistre un bannissement ; remplace le précédent de cette identité.
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError>;
}

/// Utilisateur inconnu, ou erreur de stockage.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TargetError {
    /// Aucun utilisateur avec cet identifiant.
    #[error("utilisateur introuvable")]
    NotFound,
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

fn require_user<S: UserDirectory>(store: &S, id: UserId) -> Result<UserRecord, TargetError> {
    store.user_by_id(id)?.ok_or(TargetError::NotFound)
}

/// Bannit une identité connue, connectée ou non.
pub(crate) fn ban<S>(store: &mut S, ban: &BanRecord) -> Result<(), TargetError>
where
    S: UserDirectory + BanWriter,
{
    require_user(store, ban.user_id)?;
    store.record_ban(ban)?;
    Ok(())
}

/// Enregistre le rôle d'un utilisateur connu ; rend sa clé publique, pour
/// savoir s'il est admin par le fichier de configuration.
pub(crate) fn set_role<S>(store: &mut S, user: UserId, role: Role) -> Result<PublicKey, TargetError>
where
    S: UserDirectory + RoleWriter,
{
    let record = require_user(store, user)?;
    store.set_role(user, role)?;
    Ok(record.public_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login::{BanLookup, UserWriter};
    use crate::storage::SqliteStore;
    use crate::storage::memory::MemoryStore;
    use disvoice_protocol::{BanDuration, BanSeconds, Nickname};

    trait Store: UserDirectory + RoleWriter + BanWriter + BanLookup + UserWriter {}
    impl<S: UserDirectory + RoleWriter + BanWriter + BanLookup + UserWriter> Store for S {}

    fn scenario<S: Store>(mut store: S) {
        let key = PublicKey::from_bytes([1; 32]);
        let alice = store
            .create_user(&key, &Nickname::new("alice").unwrap(), Timestamp(0))
            .unwrap()
            .id;
        let admin = UserId::new(99).unwrap();
        assert_eq!(set_role(&mut store, alice, Role::Admin).unwrap(), key);
        assert_eq!(store.user_by_id(alice).unwrap().unwrap().role, Role::Admin);
        assert!(matches!(
            set_role(&mut store, admin, Role::Admin),
            Err(TargetError::NotFound)
        ));
        let seconds = BanSeconds::new(60).unwrap();
        let temporary = BanDuration::Temporary { seconds }.expiry_from(Timestamp(0));
        let mut record = BanRecord {
            user_id: alice,
            banned_by: alice,
            created_at: Timestamp(0),
            expiry: temporary,
        };
        ban(&mut store, &record).unwrap();
        assert_eq!(store.ban_of(alice).unwrap(), Some(temporary));
        record.expiry = BanExpiry::Permanent;
        ban(&mut store, &record).unwrap();
        assert_eq!(store.ban_of(alice).unwrap(), Some(BanExpiry::Permanent));
        record.user_id = admin;
        assert!(matches!(
            ban(&mut store, &record),
            Err(TargetError::NotFound)
        ));
    }

    #[test]
    fn roles_and_bans_in_memory() {
        scenario(MemoryStore::default());
    }

    #[test]
    fn roles_and_bans_in_sqlite() {
        scenario(SqliteStore::open_in_memory().unwrap());
    }
}
