//! Picture of the server (migration 0020): content, public identifier and
//! size, on the row of the settings, and whether it is enabled. The
//! reference of the content is counted by a trigger.

use disvoice_protocol::{AvatarId, AvatarSize, FeatureState};
use rusqlite::{OptionalExtension, params};

use super::files::{count_to_sql, hash_from_sql};
use super::profile_parts::feature_to_sql;
use super::{SqliteStore, decode};
use crate::files::BlobHash;
use crate::server_photo::{ServerPhotoReader, ServerPhotoSwitch, ServerPhotoWriter, StoredPhoto};
use crate::storage::StoreError;

/// A new public identifier: 32 random hexadecimal characters, drawn by
/// SQLite like those of the profile pictures.
const NEW_ID: &str = "lower(hex(randomblob(16)))";

impl ServerPhotoReader for SqliteStore {
    fn server_photo(&self) -> Result<Option<StoredPhoto>, StoreError> {
        let row: Option<(Option<String>, Option<String>, Option<i64>)> = self
            .connection
            .query_row(
                "SELECT photo, photo_id, photo_size FROM settings WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        match row {
            None | Some((None, None, None)) => Ok(None),
            Some((Some(content), Some(id), Some(size))) => Ok(Some(StoredPhoto {
                id: decode(AvatarId::new(id))?,
                content: hash_from_sql(&content)?,
                size: decode(AvatarSize::new(decode(u64::try_from(size))?))?,
            })),
            Some(_) => Err(StoreError::Corrupt(
                "inconsistent picture of the server".into(),
            )),
        }
    }
}

impl ServerPhotoWriter for SqliteStore {
    fn put_server_photo(
        &mut self,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError> {
        let sql = format!(
            "UPDATE settings SET photo = ?1, photo_id = {NEW_ID}, photo_size = ?2
             WHERE id = 1 RETURNING photo_id"
        );
        let id: String = self.connection.query_row(
            &sql,
            params![content.as_str(), count_to_sql(size.get())?],
            |row| row.get(0),
        )?;
        decode(AvatarId::new(id))
    }

    fn clear_server_photo(&mut self) -> Result<bool, StoreError> {
        let cleared = self.connection.execute(
            "UPDATE settings SET photo = NULL, photo_id = NULL, photo_size = NULL
             WHERE id = 1 AND photo IS NOT NULL",
            [],
        )?;
        Ok(cleared == 1)
    }
}

impl ServerPhotoSwitch for SqliteStore {
    fn set_server_photo_state(&mut self, state: FeatureState) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE settings SET server_photo = ?1 WHERE id = 1",
            [feature_to_sql(state)],
        )?;
        Ok(())
    }
}
