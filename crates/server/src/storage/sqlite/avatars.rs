//! Profile pictures (migration 0016): content, public identifier and size,
//! on the row of the member. The reference of the content is counted by a
//! trigger.

use disvoice_protocol::{AvatarId, AvatarSize, UserId};
use rusqlite::{OptionalExtension, params};

use super::files::{count_to_sql, hash_from_sql};
use super::{SqliteStore, decode, id_to_sql};
use crate::files::BlobHash;
use crate::profile::{AvatarReader, AvatarWriter};
use crate::storage::StoreError;

/// A new public identifier: 32 random hexadecimal characters, drawn by
/// SQLite like those of the GIFs, telling nothing of the content.
const NEW_ID: &str = "lower(hex(randomblob(16)))";

impl AvatarReader for SqliteStore {
    fn avatar_of(&self, user: UserId) -> Result<Option<AvatarId>, StoreError> {
        let id: Option<Option<String>> = self
            .connection
            .query_row(
                "SELECT avatar_id FROM users WHERE id = ?1",
                [id_to_sql(user)?],
                |row| row.get(0),
            )
            .optional()?;
        decode(id.flatten().map(AvatarId::new).transpose())
    }

    fn avatar_content(&self, id: &AvatarId) -> Result<Option<BlobHash>, StoreError> {
        let hash: Option<String> = self
            .connection
            .query_row(
                "SELECT avatar FROM users WHERE avatar_id = ?1",
                [id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        hash.as_deref().map(hash_from_sql).transpose()
    }
}

impl AvatarWriter for SqliteStore {
    fn put_avatar(
        &mut self,
        user: UserId,
        content: &BlobHash,
        size: AvatarSize,
    ) -> Result<AvatarId, StoreError> {
        let sql = format!(
            "UPDATE users SET avatar = ?2, avatar_id = {NEW_ID}, avatar_size = ?3
             WHERE id = ?1 RETURNING avatar_id"
        );
        let id: String = self.connection.query_row(
            &sql,
            params![
                id_to_sql(user)?,
                content.as_str(),
                count_to_sql(size.get())?
            ],
            |row| row.get(0),
        )?;
        decode(AvatarId::new(id))
    }

    fn clear_avatar(&mut self, user: UserId) -> Result<bool, StoreError> {
        let cleared = self.connection.execute(
            "UPDATE users SET avatar = NULL, avatar_id = NULL, avatar_size = NULL
             WHERE id = ?1 AND avatar IS NOT NULL",
            [id_to_sql(user)?],
        )?;
        Ok(cleared == 1)
    }
}
