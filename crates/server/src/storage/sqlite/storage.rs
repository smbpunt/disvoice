//! Storage: bytes counted by the quotas, view of the storage (F255 to
//! F259), messages a cleanup may remove (`candidates`).

use disvoice_protocol::{
    ChannelStorage, DirectStorage, FileName, FileSize, LARGEST_FILES, MAX_STORAGE_CHANNELS,
    Nickname, StoredFile, Timestamp, UserId,
};
use rusqlite::OptionalExtension;

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::cleanup::{StorageReader, StorageUsage};
use crate::files::UsageReader;
use crate::server_photo::ServerPhotoReader;
use crate::server_theme::background_bytes;
use crate::storage::StoreError;

mod candidates;

fn bytes(value: i64) -> Result<u64, StoreError> {
    decode(u64::try_from(value))
}

impl UsageReader for SqliteStore {
    fn stored_bytes(&self) -> Result<u64, StoreError> {
        let sum: i64 =
            self.connection
                .query_row("SELECT COALESCE(SUM(size), 0) FROM blobs", [], |row| {
                    row.get(0)
                })?;
        bytes(sum)
    }

    fn server_usage(&self) -> Result<u64, StoreError> {
        let pending: i64 = self.connection.query_row(
            "SELECT COALESCE(SUM(CASE WHEN file_hash IS NULL THEN size ELSE 0 END
                    + CASE WHEN thumbnail_hash IS NULL THEN COALESCE(thumbnail_size, 0)
                      ELSE 0 END), 0)
             FROM uploads",
            [],
            |row| row.get(0),
        )?;
        Ok(self.stored_bytes()?.saturating_add(bytes(pending)?))
    }

    fn member_usage(&self, user: UserId) -> Result<u64, StoreError> {
        let sum: i64 = self.connection.query_row(
            "SELECT (SELECT COALESCE(SUM(a.size), 0) FROM attachments a
                     JOIN messages m ON m.id = a.message_id WHERE m.author_id = ?1)
                  + (SELECT COALESCE(SUM(size), 0) FROM uploads
                     WHERE user_id = ?1 AND target IN ('channel', 'avatar'))
                  + (SELECT COALESCE(avatar_size, 0) FROM users WHERE id = ?1)",
            [id_to_sql(user)?],
            |row| row.get(0),
        )?;
        bytes(sum)
    }

    fn avatar_bytes(&self, user: UserId) -> Result<u64, StoreError> {
        let size: Option<i64> = self
            .connection
            .query_row(
                "SELECT avatar_size FROM users WHERE id = ?1",
                [id_to_sql(user)?],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        bytes(size.unwrap_or(0))
    }
}

impl SqliteStore {
    /// Bytes of the contents held by profile pictures, each content once
    /// (F255, F299).
    fn avatars_bytes(&self) -> Result<u64, StoreError> {
        let sum: i64 = self.connection.query_row(
            "SELECT COALESCE(SUM(size), 0) FROM blobs
             WHERE hash IN (SELECT avatar FROM users WHERE avatar IS NOT NULL)",
            [],
            |row| row.get(0),
        )?;
        bytes(sum)
    }

    /// Bytes of the contents of the preview pictures, each content once
    /// (F389).
    fn link_previews_bytes(&self) -> Result<u64, StoreError> {
        let sum: i64 = self.connection.query_row(
            "SELECT COALESCE(SUM(size), 0) FROM blobs
             WHERE hash IN (SELECT thumbnail_hash FROM link_previews
                            UNION SELECT picture_hash FROM link_previews)",
            [],
            |row| row.get(0),
        )?;
        bytes(sum)
    }

    /// Conversations, their messages, their files and the size of these
    /// files, all conversations together (F369).
    fn direct_storage(&self) -> Result<DirectStorage, StoreError> {
        let (conversations, messages, files, size): (i64, i64, i64, i64) =
            self.connection.query_row(
                "SELECT (SELECT COUNT(*) FROM conversations),
                        (SELECT COUNT(*) FROM messages m
                         JOIN channels c ON c.id = m.channel_id AND c.place <> 'layout'),
                        COUNT(a.id), COALESCE(SUM(a.size), 0)
                 FROM attachments a
                 JOIN messages m ON m.id = a.message_id
                 JOIN channels c ON c.id = m.channel_id AND c.place <> 'layout'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
        let number = |value: i64| decode(u64::try_from(value));
        Ok(DirectStorage {
            conversations: number(conversations)?,
            messages: number(messages)?,
            files: number(files)?,
            bytes: bytes(size)?,
        })
    }

    fn heaviest_channels(&self) -> Result<Vec<ChannelStorage>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT c.id, COUNT(DISTINCT m.id), COUNT(a.id), COALESCE(SUM(a.size), 0)
             FROM channels c
             LEFT JOIN messages m ON m.channel_id = c.id
             LEFT JOIN attachments a ON a.message_id = m.id
             WHERE c.place = 'layout'
             GROUP BY c.id
             ORDER BY 4 DESC, 2 DESC, c.id
             LIMIT ?1",
        )?;
        let rows = statement.query_map([MAX_STORAGE_CHANNELS as i64], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        rows.map(|row| {
            let (id, messages, files, size): (i64, i64, i64, i64) = row?;
            Ok(ChannelStorage {
                channel_id: id_from_sql(id)?,
                messages: bytes(messages)?,
                files: bytes(files)?,
                bytes: bytes(size)?,
            })
        })
        .collect()
    }

    fn largest_files(&self) -> Result<Vec<StoredFile>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT a.id, m.channel_id, m.id, a.name, a.size, u.nickname, m.created_at
             FROM attachments a
             JOIN messages m ON m.id = a.message_id
             JOIN channels c ON c.id = m.channel_id AND c.place = 'layout'
             JOIN users u ON u.id = m.author_id
             ORDER BY a.size DESC, a.id
             LIMIT ?1",
        )?;
        type Row = (i64, i64, i64, String, i64, String, i64);
        let rows = statement.query_map([LARGEST_FILES as i64], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        })?;
        rows.map(|row| {
            let (id, channel, message, name, size, nickname, created_at): Row = row?;
            Ok(StoredFile {
                file_id: id_from_sql(id)?,
                channel_id: id_from_sql(channel)?,
                message_id: id_from_sql(message)?,
                name: decode(FileName::new(name))?,
                size: decode(FileSize::new(bytes(size)?))?,
                author_nickname: decode(Nickname::new(nickname))?,
                created_at: Timestamp(created_at),
            })
        })
        .collect()
    }
}

impl StorageReader for SqliteStore {
    fn storage_usage(&self) -> Result<StorageUsage, StoreError> {
        let database: i64 = self.connection.query_row(
            "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()",
            [],
            |row| row.get(0),
        )?;
        Ok(StorageUsage {
            database_bytes: bytes(database)?,
            files_bytes: self.stored_bytes()?,
            gif_library_bytes: self.library_bytes()?,
            avatars_bytes: self.avatars_bytes()?,
            server_photo_bytes: self.server_photo()?.map_or(0, |photo| photo.size.get()),
            server_theme_bytes: background_bytes(self)?,
            link_previews_bytes: self.link_previews_bytes()?,
            direct: self.direct_storage()?,
            channels: self.heaviest_channels()?,
            largest: self.largest_files()?,
        })
    }
}
