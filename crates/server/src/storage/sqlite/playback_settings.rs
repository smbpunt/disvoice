//! Settings of the music and videos (migration 0026), in the row of the
//! settings: `playback_enabled` and `companion_key` (F542, F545).

use disvoice_protocol::{FeatureState, PublicKey};
use rusqlite::{Connection, OptionalExtension};

use super::profile_parts::{feature_from_sql, feature_to_sql};
use super::{RightsTouch, SqliteStore, decode};
use crate::playback::settings::{CompanionKey, PlaybackSettings, PlaybackSettingsWriter};
use crate::storage::StoreError;

/// Settings stored; `None` on a database without settings yet.
pub(super) fn read(connection: &Connection) -> Result<Option<PlaybackSettings>, StoreError> {
    let row: Option<(String, Option<[u8; 32]>)> = connection
        .query_row(
            "SELECT playback_enabled, companion_key FROM settings WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    row.map(|(state, key)| {
        let key = key.map(PublicKey::from_bytes).map(CompanionKey::new);
        Ok(PlaybackSettings {
            state: feature_from_sql(&state)?,
            companion_key: key.map(decode).transpose()?,
        })
    })
    .transpose()
}

impl PlaybackSettingsWriter for SqliteStore {
    fn set_playback_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET playback_enabled = ?1 WHERE id = 1",
            [feature_to_sql(state)],
        )?;
        // Who may launch depends on it (F542).
        self.rights = RightsTouch::Touched;
        Ok(())
    }

    fn set_companion_key(&mut self, key: Option<CompanionKey>) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET companion_key = ?1 WHERE id = 1",
            [key.map(|key| *key.get().as_bytes())],
        )?;
        Ok(())
    }
}
