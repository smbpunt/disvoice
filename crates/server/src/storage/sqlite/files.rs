//! Contents and files of the messages (migrations 0009, 0016). The
//! references of each content are counted by triggers; the uploads are in
//! `uploads`.

use disvoice_protocol::{ChannelId, FileId, FilePolicy, ImageFormat, MessageId, UploadId};
use rusqlite::{OptionalExtension, params};

use super::{SqliteStore, decode, id_from_sql, id_to_sql, search};
use crate::chat::{AttachmentWriter, Contents, StoredGif};
use crate::files::{BlobHash, BlobIndex, FileReader, StoredBlob};
use crate::storage::StoreError;

/// Format of an image as written in the columns `format`.
pub(super) fn format_to_sql(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
    }
}

pub(super) fn format_from_sql(text: &str) -> Result<ImageFormat, StoreError> {
    match text {
        "png" => Ok(ImageFormat::Png),
        "jpeg" => Ok(ImageFormat::Jpeg),
        "webp" => Ok(ImageFormat::Webp),
        "gif" => Ok(ImageFormat::Gif),
        other => Err(StoreError::Corrupt(format!(
            "unknown image format: {other}"
        ))),
    }
}

/// Who sends files, as written in the column `channels.files`.
pub(super) fn files_to_sql(files: FilePolicy) -> &'static str {
    match files {
        FilePolicy::Everyone => "everyone",
        FilePolicy::Admins => "admins",
        FilePolicy::Nobody => "nobody",
    }
}

pub(super) fn files_from_sql(text: &str) -> Result<FilePolicy, StoreError> {
    match text {
        "everyone" => Ok(FilePolicy::Everyone),
        "admins" => Ok(FilePolicy::Admins),
        "nobody" => Ok(FilePolicy::Nobody),
        other => Err(StoreError::Corrupt(format!(
            "unknown file setting: {other}"
        ))),
    }
}

pub(super) fn hash_from_sql(text: &str) -> Result<BlobHash, StoreError> {
    BlobHash::parse(text).ok_or_else(|| StoreError::Corrupt(format!("invalid hash: {text}")))
}

pub(super) fn optional_hash(text: Option<String>) -> Result<Option<BlobHash>, StoreError> {
    text.as_deref().map(hash_from_sql).transpose()
}

/// Contents read by `sql`, whose first column is a hash.
fn hashes(connection: &rusqlite::Connection, sql: &str) -> Result<Vec<BlobHash>, StoreError> {
    let mut statement = connection.prepare_cached(sql)?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|hash| hash_from_sql(&hash?)).collect()
}

pub(super) fn count_to_sql(value: u64) -> Result<i64, StoreError> {
    decode(i64::try_from(value))
}

pub(super) fn unsigned(value: i64) -> Result<u64, StoreError> {
    decode(u64::try_from(value))
}

impl BlobIndex for SqliteStore {
    fn take_unreferenced(&mut self) -> Result<Vec<BlobHash>, StoreError> {
        hashes(
            &self.connection,
            "DELETE FROM blobs WHERE refs = 0 RETURNING hash",
        )
    }

    fn blob_hashes(&self) -> Result<Vec<BlobHash>, StoreError> {
        hashes(&self.connection, "SELECT hash FROM blobs")
    }
}

impl FileReader for SqliteStore {
    fn file_policy(&self, channel: ChannelId) -> Result<Option<FilePolicy>, StoreError> {
        let files: Option<String> = self
            .connection
            .query_row(
                "SELECT files FROM channels WHERE id = ?1",
                [id_to_sql(channel)?],
                |row| row.get(0),
            )
            .optional()?;
        files.as_deref().map(files_from_sql).transpose()
    }

    fn stored_file(&self, id: FileId) -> Result<Option<StoredBlob>, StoreError> {
        let row: Option<(i64, i64, String, Option<String>)> = self
            .connection
            .query_row(
                "SELECT a.message_id, m.channel_id, a.blob, a.thumbnail
                 FROM attachments a JOIN messages m ON m.id = a.message_id WHERE a.id = ?1",
                [id_to_sql(id)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        row.map(|(message, channel, file, thumbnail)| {
            Ok(StoredBlob {
                message: id_from_sql(message)?,
                channel: id_from_sql(channel)?,
                file: hash_from_sql(&file)?,
                thumbnail: optional_hash(thumbnail)?,
            })
        })
        .transpose()
    }
}

impl AttachmentWriter for SqliteStore {
    /// The files and the indexed words of the message change together
    /// (F245); an upload without its file would be an inconsistent database.
    fn attach(&mut self, message: MessageId, uploads: &[UploadId]) -> Result<(), StoreError> {
        let message = id_to_sql(message)?;
        let transaction = self.connection.savepoint()?;
        for (rank, upload) in (0_i64..).zip(uploads) {
            let upload = id_to_sql(*upload)?;
            let inserted = transaction.execute(
                "INSERT INTO attachments (message_id, rank, name, size, format, width, height,
                                          blob, thumbnail)
                 SELECT ?1, ?2, name, size, format, width, height, file_hash, thumbnail_hash
                 FROM uploads WHERE id = ?3 AND file_hash IS NOT NULL",
                params![message, rank, upload],
            )?;
            if inserted != 1 {
                return Err(StoreError::Corrupt(format!("upload {upload} not ready")));
            }
            transaction.execute("DELETE FROM uploads WHERE id = ?1", [upload])?;
        }
        search::refresh(&transaction, message)?;
        transaction.commit()?;
        Ok(())
    }

    fn attach_gif(&mut self, message: MessageId, gif: &StoredGif) -> Result<Contents, StoreError> {
        self.insert_gif_file(message, gif)
    }

    fn detach(&mut self, message: MessageId, files: &[FileId]) -> Result<(), StoreError> {
        if files.is_empty() {
            return Ok(());
        }
        let message = id_to_sql(message)?;
        let transaction = self.connection.savepoint()?;
        for file in files {
            transaction.execute(
                "DELETE FROM attachments WHERE id = ?1 AND message_id = ?2",
                params![id_to_sql(*file)?, message],
            )?;
        }
        search::refresh(&transaction, message)?;
        transaction.commit()?;
        Ok(())
    }
}
