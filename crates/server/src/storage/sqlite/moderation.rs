//! Rôles, bannissements et réglages modifiés par les admins.

use disvoice_protocol::{BanExpiry, Role, ServerName, UserId};
use rusqlite::params;

use super::users::role_to_sql;
use super::{SqliteStore, id_to_sql};
use crate::administration::SettingsWriter;
use crate::auth::login::UserRecord;
use crate::auth::password::PasswordDigest;
use crate::moderation::{BanRecord, BanWriter, RoleWriter, UserDirectory};
use crate::storage::StoreError;

impl UserDirectory for SqliteStore {
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError> {
        self.user_where("id = ?1", &id_to_sql(id)?)
    }
}

impl RoleWriter for SqliteStore {
    fn set_role(&mut self, user: UserId, role: Role) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE users SET role = ?2 WHERE id = ?1",
            params![id_to_sql(user)?, role_to_sql(role)],
        )?;
        Ok(())
    }
}

impl BanWriter for SqliteStore {
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError> {
        let expires_at = match ban.expiry {
            BanExpiry::Permanent => None,
            BanExpiry::Until { at } => Some(at.0),
        };
        self.connection.execute(
            "INSERT INTO bans (user_id, banned_by, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (user_id) DO UPDATE SET banned_by = excluded.banned_by,
             created_at = excluded.created_at, expires_at = excluded.expires_at",
            params![
                id_to_sql(ban.user_id)?,
                id_to_sql(ban.banned_by)?,
                ban.created_at.0,
                expires_at
            ],
        )?;
        Ok(())
    }
}

impl SettingsWriter for SqliteStore {
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET name = ?1 WHERE id = 1",
            [name.as_str()],
        )?;
        Ok(())
    }

    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET password_hash = ?1 WHERE id = 1",
            [digest.map(PasswordDigest::as_str)],
        )?;
        Ok(())
    }
}
