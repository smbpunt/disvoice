//! Opérations de modération sur le stockage, à exécuter d'un bloc dans le
//! thread de la base. Les traits sont définis ici, côté consommateur.
//!
//! Admins et bannissements sont rangés par clé publique : on peut déclarer
//! admin ou bannir une identité qui ne s'est jamais connectée.

use disvoice_protocol::{BanExpiry, PublicKey, Role, ServerMute, Timestamp, UserId};

use crate::auth::login::UserRecord;
use crate::storage::StoreError;

/// Recherche d'un utilisateur par identifiant.
pub(crate) trait UserDirectory {
    /// Utilisateur, connecté ou non.
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError>;
}

/// Liste des clés admins.
pub(crate) trait AdminKeys {
    /// Clés admins, triées par octets : l'ordre est stable d'une lecture à
    /// l'autre (la révision de la configuration en dépend).
    fn admin_keys(&self) -> Result<Vec<PublicKey>, StoreError>;
    /// Ajoute une clé admin ; sans effet si elle y est déjà.
    fn add_admin_key(&mut self, key: &PublicKey, now: Timestamp) -> Result<(), StoreError>;
    /// Retire une clé admin ; sans effet si elle n'y est pas.
    fn remove_admin_key(&mut self, key: &PublicKey) -> Result<(), StoreError>;
}

/// Bannissement à enregistrer (F41). La clé peut être celle d'une identité
/// jamais vue : elle sera refusée à sa première connexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanRecord {
    /// Identité bannie, connue ou non.
    pub(crate) public_key: PublicKey,
    /// Admin auteur du bannissement ; `None` s'il n'est pas connu.
    pub(crate) banned_by: Option<UserId>,
    /// Date du bannissement.
    pub(crate) created_at: Timestamp,
    /// Fin du bannissement.
    pub(crate) expiry: BanExpiry,
}

/// Bannissement tel que lu en base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyBan {
    /// Identité bannie.
    pub(crate) public_key: PublicKey,
    /// Fin du bannissement.
    pub(crate) expiry: BanExpiry,
}

/// Écriture des bannissements.
pub(crate) trait BanWriter {
    /// Enregistre un bannissement ; remplace le précédent de cette identité.
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError>;
    /// Lève le bannissement de cette identité ; `false` s'il n'y en avait pas.
    fn remove_ban(&mut self, key: &PublicKey) -> Result<bool, StoreError>;
}

/// Liste des bannissements.
pub(crate) trait BanList {
    /// Bannissements, actifs ou expirés, triés par clé : l'ordre est stable
    /// d'une lecture à l'autre (la révision de la configuration en dépend).
    fn bans(&self) -> Result<Vec<KeyBan>, StoreError>;
}

/// Micros coupés par un admin, conservés par clé publique (F109) : ni une
/// reconnexion ni un redémarrage ne les lèvent. Hors du fichier miroir.
pub(crate) trait MuteStore {
    /// Coupe ou rétablit le micro de cette identité ; sans effet s'il l'est
    /// déjà.
    fn set_voice_mute(
        &mut self,
        key: &PublicKey,
        state: ServerMute,
        now: Timestamp,
    ) -> Result<(), StoreError>;
    /// Utilisateurs connus dont le micro est coupé.
    fn muted_users(&self) -> Result<Vec<UserId>, StoreError>;
}

/// Refus d'une opération de modération, ou erreur de stockage.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ModerationError {
    /// Utilisateur inconnu, ou identité non bannie.
    #[error("cible introuvable")]
    NotFound,
    /// L'opération retirerait le dernier admin.
    #[error("dernier admin")]
    LastAdmin,
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

fn require_user<S: UserDirectory>(store: &S, id: UserId) -> Result<UserRecord, ModerationError> {
    store.user_by_id(id)?.ok_or(ModerationError::NotFound)
}

/// Conditions d'un bannissement demandé par un admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BanTerms {
    /// Admin auteur du bannissement.
    pub(crate) banned_by: UserId,
    /// Date du bannissement.
    pub(crate) created_at: Timestamp,
    /// Fin du bannissement.
    pub(crate) expiry: BanExpiry,
}

/// Bannit l'identité d'un utilisateur connu, connecté ou non.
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

/// Lève le bannissement d'une identité ; `NotFound` si elle n'est pas bannie.
pub(crate) fn unban<S: BanWriter>(store: &mut S, key: &PublicKey) -> Result<(), ModerationError> {
    if store.remove_ban(key)? {
        Ok(())
    } else {
        Err(ModerationError::NotFound)
    }
}

/// Coupe ou rétablit le micro d'un utilisateur connu, connecté ou non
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

/// Retirer `target` des admins laisserait-il le serveur sans admin ?
pub(crate) fn removes_last_admin(admins: &[PublicKey], target: &PublicKey) -> bool {
    admins.len() == 1 && admins.contains(target)
}

/// Enregistre le rôle d'un utilisateur connu : sa clé entre dans les admins
/// ou en sort. Rétrograder le dernier admin est refusé.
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
