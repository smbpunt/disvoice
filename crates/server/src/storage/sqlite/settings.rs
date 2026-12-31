//! Server settings, first start and admin token.

use disvoice_protocol::{
    AdminToken, AlertPercent, Bitrate, GifLibraryState, MaxFileSize, PriorityAttenuation,
    QuotaBytes, ServerName, StorageLimits, Timestamp, UserId,
};
use rusqlite::{OptionalExtension, params};

use super::layout::insert_layout;
use super::{SqliteStore, decode, id_to_sql};
use crate::auth::admin_token::AdminTokenStore;
use crate::auth::password::PasswordDigest;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::config::MaxUsers;
use crate::server_info::{ServerSettings, SettingsStore};
use crate::storage::StoreError;

impl BootstrapStore for SqliteStore {
    fn is_initialized(&self) -> Result<bool, StoreError> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM settings", [], |row| row.get(0))?;
        Ok(count > 0)
    }

    fn initialize(
        &mut self,
        settings: &InitialSettings,
        layout: &InitialLayout,
    ) -> Result<(), StoreError> {
        // Savepoint: alone, a transaction; within that of
        // the caller (application of a configuration), it nests in it.
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "INSERT INTO settings (id, name, password_hash, admin_token, created_at)
             VALUES (1, ?1, ?2, ?3, ?4)",
            params![
                settings.name.as_str(),
                settings.password.as_ref().map(PasswordDigest::as_str),
                settings.admin_token.to_hex(),
                settings.now.0
            ],
        )?;
        insert_layout(&transaction, layout)?;
        transaction.commit()?;
        self.touch_rights();
        Ok(())
    }
}

type SettingsRow = (
    (String, Option<String>),
    [u32; 3],
    [Option<i64>; 4],
    String,
    [String; 3],
    [String; 5],
);

/// State of the GIF library as written in `settings.gif_library` (F252).
pub(super) fn gif_library_to_sql(state: GifLibraryState) -> &'static str {
    match state {
        GifLibraryState::Enabled => "enabled",
        GifLibraryState::Disabled => "disabled",
    }
}

fn gif_library_from_sql(text: &str) -> Result<GifLibraryState, StoreError> {
    match text {
        "enabled" => Ok(GifLibraryState::Enabled),
        "disabled" => Ok(GifLibraryState::Disabled),
        other => Err(StoreError::Corrupt(format!(
            "unknown GIF library state: {other}"
        ))),
    }
}

/// Storage limits read from their columns (F259).
fn limits_from_sql(
    [max, total, member, alert]: [Option<i64>; 4],
) -> Result<StorageLimits, StoreError> {
    let bytes = |value: i64| decode(u64::try_from(value));
    let quota = |value: Option<i64>| {
        value
            .map(|value| decode(QuotaBytes::new(bytes(value)?)))
            .transpose()
    };
    let max = max.ok_or_else(|| StoreError::Corrupt("max_file_bytes missing".into()))?;
    let alert = alert.ok_or_else(|| StoreError::Corrupt("storage_alert_percent missing".into()))?;
    Ok(StorageLimits {
        max_file_bytes: decode(MaxFileSize::new(bytes(max)?))?,
        total_quota_bytes: quota(total)?,
        member_quota_bytes: quota(member)?,
        alert_percent: decode(AlertPercent::new(decode(u64::try_from(alert))?))?,
    })
}

impl SettingsStore for SqliteStore {
    fn server_settings(&self) -> Result<ServerSettings, StoreError> {
        let row: Option<SettingsRow> = self
            .connection
            .query_row(
                "SELECT name, password_hash, max_users, default_bitrate_kbps,
                        max_file_bytes, total_quota_bytes,
                        member_quota_bytes, storage_alert_percent, gif_library,
                        profile_photos, profile_links, profile_taglines,
                        direct_messages, direct_groups, direct_keep, server_photo,
                        link_previews, priority_attenuation_percent
                 FROM settings WHERE id = 1",
                [],
                |row| {
                    Ok((
                        (row.get(0)?, row.get(1)?),
                        [row.get(2)?, row.get(3)?, row.get(17)?],
                        [row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?],
                        row.get(8)?,
                        [row.get(9)?, row.get(10)?, row.get(11)?],
                        [
                            row.get(12)?,
                            row.get(13)?,
                            row.get(14)?,
                            row.get(15)?,
                            row.get(16)?,
                        ],
                    ))
                },
            )
            .optional()?;
        let ((name, password), numbers, limits, gifs, profile, switches) =
            row.ok_or(StoreError::NotInitialized)?;
        let [max_users, default_bitrate, attenuation] = numbers;
        let [messages, groups, keep, server_photo, link_previews] = switches;
        Ok(ServerSettings {
            name: decode(ServerName::new(name))?,
            password: password
                .map(PasswordDigest::parse)
                .transpose()
                .map_err(|error| StoreError::Corrupt(error.to_string()))?,
            max_users: decode(MaxUsers::new(max_users))?,
            default_bitrate: decode(Bitrate::from_kbps(default_bitrate))?,
            video: super::video_limits::read(&self.connection)?
                .ok_or(StoreError::NotInitialized)?,
            priority_attenuation: decode(PriorityAttenuation::from_percent(attenuation))?,
            limits: limits_from_sql(limits)?,
            gif_library: gif_library_from_sql(&gifs)?,
            profile_features: super::profile_parts::features_from_sql(profile)?,
            direct: super::profile_parts::direct_from_sql([messages, groups])?,
            direct_keep: super::layout::retention_from_sql(&keep)?,
            server_photo: super::profile_parts::feature_from_sql(&server_photo)?,
            link_previews: super::profile_parts::feature_from_sql(&link_previews)?,
            playback: super::playback_settings::read(&self.connection)?
                .ok_or(StoreError::NotInitialized)?,
        })
    }
}

impl AdminTokenStore for SqliteStore {
    fn pending_admin_token(&self) -> Result<Option<AdminToken>, StoreError> {
        let token: Option<Option<String>> = self
            .connection
            .query_row("SELECT admin_token FROM settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;
        token
            .flatten()
            .map(|text| decode(AdminToken::from_hex(&text)))
            .transpose()
    }

    fn consume_admin_token(&mut self, user: UserId, now: Timestamp) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        transaction.execute("UPDATE settings SET admin_token = NULL WHERE id = 1", [])?;
        transaction.execute(
            "INSERT INTO role_holders (public_key, role_id, given_at)
             SELECT u.public_key, r.id, ?2 FROM users u, roles r
             WHERE u.id = ?1 AND r.kind = 'admin'
             ON CONFLICT (public_key, role_id) DO NOTHING",
            params![id_to_sql(user)?, now.0],
        )?;
        transaction.commit()?;
        self.touch_roles();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login::UserWriter;
    use crate::auth::password;
    use disvoice_protocol::{Nickname, PublicKey, ServerPassword};

    fn settings() -> InitialSettings {
        let digest = password::hash(&ServerPassword::new("secret").unwrap()).unwrap();
        InitialSettings {
            name: ServerName::new("Serveur").unwrap(),
            password: Some(digest),
            admin_token: AdminToken::from_bytes([7; 16]),
            now: Timestamp(0),
        }
    }

    #[test]
    fn initialize_stores_settings_and_token() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        assert!(matches!(
            store.server_settings(),
            Err(StoreError::NotInitialized)
        ));
        store
            .initialize(&settings(), &InitialLayout::default())
            .unwrap();
        assert!(store.is_initialized().unwrap());
        let stored = store.server_settings().unwrap();
        assert_eq!(stored.name.as_str(), "Serveur");
        assert!(stored.password.is_some());
        assert_eq!(stored.max_users, MaxUsers::DEFAULT);
        assert_eq!(stored.default_bitrate, Bitrate::DEFAULT);
        assert_eq!(stored.priority_attenuation.percent(), 70);
        assert_eq!(stored.playback, Default::default());
        assert_eq!(
            store.pending_admin_token().unwrap(),
            Some(AdminToken::from_bytes([7; 16]))
        );
        assert!(
            store
                .initialize(&settings(), &InitialLayout::default())
                .is_err()
        );
    }

    #[test]
    fn consuming_token_promotes_user_and_clears_token() {
        let mut store = SqliteStore::open_in_memory().unwrap();
        store
            .initialize(&settings(), &InitialLayout::default())
            .unwrap();
        let key = PublicKey::from_bytes([1; 32]);
        let user = store
            .create_user(&key, &Nickname::new("alice").unwrap(), Timestamp(0))
            .unwrap();
        store.consume_admin_token(user.id, Timestamp(5)).unwrap();
        assert_eq!(store.pending_admin_token().unwrap(), None);
        assert!(store.powers_now(user.id).unwrap().is_admin());
    }
}
