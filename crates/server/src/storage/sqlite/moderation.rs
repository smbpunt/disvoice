//! Admin keys, bans and settings modified by admins.

use disvoice_protocol::{
    BanExpiry, GifLibraryState, PriorityAttenuation, PublicKey, QuotaBytes, ServerMute, ServerName,
    StorageLimits, Timestamp, UserId, VideoLimits,
};
use rusqlite::params;

use super::users::{expiry_from_sql, key_from_sql};
use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::administration::{LimitsWriter, SettingsWriter};
use crate::auth::login::UserRecord;
use crate::auth::password::PasswordDigest;
use crate::config::MaxUsers;
use crate::moderation::{
    AdminKeys, BanList, BanRecord, BanWriter, KeyBan, MuteStore, UserDirectory,
};
use crate::storage::StoreError;

impl UserDirectory for SqliteStore {
    fn user_by_id(&self, id: UserId) -> Result<Option<UserRecord>, StoreError> {
        self.user_where("id = ?1", &id_to_sql(id)?)
    }
}

impl AdminKeys for SqliteStore {
    fn admin_keys(&self) -> Result<Vec<PublicKey>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT h.public_key FROM role_holders h JOIN roles r ON r.id = h.role_id
                 WHERE r.kind = 'admin' ORDER BY h.public_key",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, Vec<u8>>(0))?;
        rows.map(|bytes| key_from_sql(bytes?)).collect()
    }

    fn add_admin_key(&mut self, key: &PublicKey, now: Timestamp) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO role_holders (public_key, role_id, given_at)
             SELECT ?1, id, ?2 FROM roles WHERE kind = 'admin'
             ON CONFLICT (public_key, role_id) DO NOTHING",
            params![key.as_bytes().as_slice(), now.0],
        )?;
        self.touch_roles()
    }

    fn remove_admin_key(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM role_holders WHERE public_key = ?1
             AND role_id IN (SELECT id FROM roles WHERE kind = 'admin')",
            [key.as_bytes().as_slice()],
        )?;
        self.touch_roles()
    }
}

impl BanWriter for SqliteStore {
    fn record_ban(&mut self, ban: &BanRecord) -> Result<(), StoreError> {
        let expires_at = match ban.expiry {
            BanExpiry::Permanent => None,
            BanExpiry::Until { at } => Some(at.0),
        };
        let banned_by = ban.banned_by.map(id_to_sql).transpose()?;
        self.connection.execute(
            "INSERT INTO bans (public_key, banned_by, created_at, expires_at, ended)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (public_key) DO UPDATE SET banned_by = excluded.banned_by,
             created_at = excluded.created_at, expires_at = excluded.expires_at,
             ended = excluded.ended",
            params![
                ban.public_key.as_bytes().as_slice(),
                banned_by,
                ban.created_at.0,
                expires_at,
                !ban.takes_effect()
            ],
        )?;
        self.touch_bans()
    }

    fn remove_ban(&mut self, key: &PublicKey) -> Result<bool, StoreError> {
        let removed = self.connection.execute(
            "DELETE FROM bans WHERE public_key = ?1",
            [key.as_bytes().as_slice()],
        )?;
        self.touch_bans()?;
        Ok(removed > 0)
    }

    fn end_ban(&mut self, key: &PublicKey) -> Result<(), StoreError> {
        let ended = self
            .connection
            .prepare_cached("UPDATE bans SET ended = 1 WHERE public_key = ?1 AND ended = 0")?
            .execute([key.as_bytes().as_slice()])?;
        if ended > 0 {
            self.touch_bans()?;
        }
        Ok(())
    }
}

impl BanList for SqliteStore {
    fn bans(&self) -> Result<Vec<KeyBan>, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT public_key, expires_at FROM bans ORDER BY public_key")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Option<i64>>(1)?))
        })?;
        rows.map(|row| {
            let (key, expires_at) = row?;
            Ok(KeyBan {
                public_key: key_from_sql(key)?,
                expiry: expiry_from_sql(expires_at),
            })
        })
        .collect()
    }
}

impl MuteStore for SqliteStore {
    fn set_voice_mute(
        &mut self,
        key: &PublicKey,
        state: ServerMute,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        let key = key.as_bytes().as_slice();
        match state {
            ServerMute::Muted => self.connection.execute(
                "INSERT INTO voice_mutes (public_key, muted_at) VALUES (?1, ?2)
                 ON CONFLICT (public_key) DO NOTHING",
                params![key, now.0],
            )?,
            ServerMute::Unmuted => self
                .connection
                .execute("DELETE FROM voice_mutes WHERE public_key = ?1", [key])?,
        };
        Ok(())
    }

    fn muted_users(&self) -> Result<Vec<UserId>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id FROM voice_mutes v JOIN users u ON u.public_key = v.public_key
             ORDER BY u.id",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, i64>(0))?;
        rows.map(|id| id_from_sql(id?)).collect()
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

impl LimitsWriter for SqliteStore {
    fn set_max_users(&mut self, max_users: MaxUsers) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET max_users = ?1 WHERE id = 1",
            [max_users.value()],
        )?;
        Ok(())
    }

    fn set_video_limits(&mut self, limits: VideoLimits) -> Result<(), StoreError> {
        super::video_limits::write(&self.connection, limits)
    }

    fn set_priority_attenuation(
        &mut self,
        attenuation: PriorityAttenuation,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET priority_attenuation_percent = ?1 WHERE id = 1",
            [attenuation.percent()],
        )?;
        Ok(())
    }

    fn set_storage_limits(&mut self, limits: StorageLimits) -> Result<(), StoreError> {
        let bytes = |value: u64| decode(i64::try_from(value));
        let quota = |value: Option<QuotaBytes>| value.map(|q| bytes(q.get())).transpose();
        self.connection.execute(
            "UPDATE settings SET max_file_bytes = ?1, total_quota_bytes = ?2,
             member_quota_bytes = ?3, storage_alert_percent = ?4 WHERE id = 1",
            params![
                bytes(limits.max_file_bytes.get())?,
                quota(limits.total_quota_bytes)?,
                quota(limits.member_quota_bytes)?,
                decode(i64::try_from(limits.alert_percent.get()))?
            ],
        )?;
        Ok(())
    }

    fn set_gif_library(&mut self, state: GifLibraryState) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET gif_library = ?1 WHERE id = 1",
            [super::settings::gif_library_to_sql(state)],
        )?;
        Ok(())
    }
}
