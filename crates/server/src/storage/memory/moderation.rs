//! Rôles, bannissements et réglages en mémoire.

use disvoice_protocol::{Role, ServerName, UserId};

use super::MemoryStore;
use crate::administration::SettingsWriter;
use crate::auth::login::UserRecord;
use crate::auth::password::PasswordDigest;
use crate::moderation::{BanRecord, BanWriter, RoleWriter, UserDirectory};
use crate::storage::StoreError;

impl UserDirectory for MemoryStore {
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError> {
        Ok(self.users.iter().find(|user| user.id == id).cloned())
    }
}

impl RoleWriter for MemoryStore {
    fn set_role(&mut self, user: UserId, role: Role) -> Result<(), StoreError> {
        if let Some(record) = self.users.iter_mut().find(|record| record.id == user) {
            record.role = role;
        }
        Ok(())
    }
}

impl BanWriter for MemoryStore {
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError> {
        self.bans.retain(|(user, _)| *user != ban.user_id);
        self.bans.push((ban.user_id, ban.expiry));
        Ok(())
    }
}

impl SettingsWriter for MemoryStore {
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError> {
        let settings = self.settings.as_mut().ok_or(StoreError::NotInitialized)?;
        settings.name = name.clone();
        Ok(())
    }

    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError> {
        let settings = self.settings.as_mut().ok_or(StoreError::NotInitialized)?;
        settings.password = digest.cloned();
        Ok(())
    }
}
