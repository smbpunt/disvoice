//! Uploads, contents and files of the messages (migration 0009). The
//! references of each content are counted by triggers.

use disvoice_protocol::{
    ChannelId, FileId, FileName, FilePolicy, FileSize, ImageFormat, MessageId, PixelSize,
    ThumbnailSize, Timestamp, UploadContent, UploadId, UploadSpec,
};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};

use super::{SqliteStore, decode, id_from_sql, id_to_sql, search};
use crate::chat::{AttachmentWriter, Contents, StoredGif};
use crate::files::{
    BlobHash, BlobIndex, Destination, FileReader, Part, PendingUpload, Signature, StoredBlob,
    UploadDraft, UploadFilter, UploadReader, UploadWriter,
};
use crate::rights::SessionKey;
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

fn format_from_sql(text: &str) -> Result<ImageFormat, StoreError> {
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

fn hash_from_sql(text: &str) -> Result<BlobHash, StoreError> {
    BlobHash::parse(text).ok_or_else(|| StoreError::Corrupt(format!("invalid hash: {text}")))
}

fn optional_hash(text: Option<String>) -> Result<Option<BlobHash>, StoreError> {
    text.as_deref().map(hash_from_sql).transpose()
}

/// Contents read by `sql`, whose first column is a hash.
fn hashes(connection: &rusqlite::Connection, sql: &str) -> Result<Vec<BlobHash>, StoreError> {
    let mut statement = connection.prepare_cached(sql)?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|hash| hash_from_sql(&hash?)).collect()
}

fn count_to_sql(value: u64) -> Result<i64, StoreError> {
    decode(i64::try_from(value))
}

const UPLOAD_COLUMNS: &str = "SELECT id, user_id, session, expires_at, channel_id, name, size,
     format, width, height, thumbnail_size, file_hash, thumbnail_hash, file_gif FROM uploads";

/// Upload row: identifiers and end of life, then the destination and the
/// announced file, then the contents and the signature.
type UploadRow = (
    [i64; 4],
    (Option<i64>, String, i64, Option<String>),
    [Option<i64>; 3],
    ([Option<String>; 2], bool),
);

fn read_upload(row: &Row<'_>) -> rusqlite::Result<UploadRow> {
    Ok((
        [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?],
        (row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?),
        [row.get(8)?, row.get(9)?, row.get(10)?],
        ([row.get(11)?, row.get(12)?], row.get(13)?),
    ))
}

/// Destination of an upload as written in `uploads.channel_id`.
fn destination_to_sql(destination: Destination) -> Result<Option<i64>, StoreError> {
    match destination {
        Destination::Channel(channel) => Ok(Some(id_to_sql(channel)?)),
        Destination::GifLibrary => Ok(None),
    }
}

fn destination_from_sql(channel: Option<i64>) -> Result<Destination, StoreError> {
    match channel {
        Some(channel) => Ok(Destination::Channel(id_from_sql(channel)?)),
        None => Ok(Destination::GifLibrary),
    }
}

fn signature_from_sql(gif: bool) -> Signature {
    if gif {
        Signature::Gif
    } else {
        Signature::Other
    }
}

fn unsigned(value: i64) -> Result<u64, StoreError> {
    decode(u64::try_from(value))
}

fn content_from_sql(
    format: Option<String>,
    [width, height, thumbnail]: [Option<i64>; 3],
) -> Result<UploadContent, StoreError> {
    match (format, width, height, thumbnail) {
        (None, None, None, None) => Ok(UploadContent::File),
        (Some(format), Some(width), Some(height), Some(thumbnail)) => Ok(UploadContent::Image {
            format: format_from_sql(&format)?,
            width: decode(PixelSize::new(unsigned(width)?))?,
            height: decode(PixelSize::new(unsigned(height)?))?,
            thumbnail_size: decode(ThumbnailSize::new(unsigned(thumbnail)?))?,
        }),
        _ => Err(StoreError::Corrupt("inconsistent upload kind".into())),
    }
}

fn upload_from_row(row: UploadRow) -> Result<PendingUpload, StoreError> {
    let (
        [id, user, session, expires_at],
        (channel, name, size, format),
        dimensions,
        ([file, thumbnail], gif),
    ) = row;
    Ok(PendingUpload {
        id: id_from_sql(id)?,
        owner: SessionKey {
            user: id_from_sql(user)?,
            serial: unsigned(session)?,
        },
        destination: destination_from_sql(channel)?,
        spec: UploadSpec {
            name: decode(FileName::new(name))?,
            size: decode(FileSize::new(unsigned(size)?))?,
            content: content_from_sql(format, dimensions)?,
        },
        file: optional_hash(file)?,
        signature: signature_from_sql(gif),
        thumbnail: optional_hash(thumbnail)?,
        expires_at: Timestamp(expires_at),
    })
}

impl UploadReader for SqliteStore {
    fn upload(&self, id: UploadId) -> Result<Option<PendingUpload>, StoreError> {
        let sql = format!("{UPLOAD_COLUMNS} WHERE id = ?1");
        let row = self
            .connection
            .query_row(&sql, [id_to_sql(id)?], read_upload)
            .optional()?;
        row.map(upload_from_row).transpose()
    }

    fn pending_count(&self, owner: SessionKey) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM uploads WHERE user_id = ?1 AND session = ?2",
            params![id_to_sql(owner.user)?, count_to_sql(owner.serial)?],
            |row| row.get(0),
        )?;
        decode(usize::try_from(count))
    }
}

impl UploadWriter for SqliteStore {
    fn insert_upload(&mut self, draft: &UploadDraft) -> Result<UploadId, StoreError> {
        let (format, width, height, thumbnail) = match draft.spec.content {
            UploadContent::File => (None, None, None, None),
            UploadContent::Image {
                format,
                width,
                height,
                thumbnail_size,
            } => (
                Some(format_to_sql(format)),
                Some(count_to_sql(width.get())?),
                Some(count_to_sql(height.get())?),
                Some(count_to_sql(thumbnail_size.get())?),
            ),
            UploadContent::Avatar { format, side } => (
                Some(format_to_sql(format.into())),
                Some(count_to_sql(side.get())?),
                Some(count_to_sql(side.get())?),
                None,
            ),
        };
        self.connection.execute(
            "INSERT INTO uploads (user_id, session, channel_id, name, size, format, width,
                                  height, thumbnail_size, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id_to_sql(draft.owner.user)?,
                count_to_sql(draft.owner.serial)?,
                destination_to_sql(draft.destination)?,
                draft.spec.name.as_str(),
                count_to_sql(draft.spec.size.get())?,
                format,
                width,
                height,
                thumbnail,
                draft.expires_at.0
            ],
        )?;
        id_from_sql(self.connection.last_insert_rowid())
    }

    fn record_part(
        &mut self,
        id: UploadId,
        part: Part,
        (hash, size): (&BlobHash, u64),
        signature: Signature,
    ) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "INSERT INTO blobs (hash, size) VALUES (?1, ?2) ON CONFLICT (hash) DO NOTHING",
            params![hash.as_str(), count_to_sql(size)?],
        )?;
        let id = id_to_sql(id)?;
        match part {
            Part::File => transaction.execute(
                "UPDATE uploads SET file_hash = ?2, file_gif = ?3
                 WHERE id = ?1 AND file_hash IS NULL",
                params![id, hash.as_str(), signature == Signature::Gif],
            )?,
            Part::Thumbnail => transaction.execute(
                "UPDATE uploads SET thumbnail_hash = ?2 WHERE id = ?1 AND thumbnail_hash IS NULL",
                params![id, hash.as_str()],
            )?,
        };
        transaction.commit()?;
        Ok(())
    }

    fn remove_uploads(&mut self, which: UploadFilter) -> Result<Vec<UploadId>, StoreError> {
        let (condition, values) = match which {
            UploadFilter::One(id) => ("id = ?1", vec![id_to_sql(id)?]),
            UploadFilter::Session(owner) => (
                "user_id = ?1 AND session = ?2",
                vec![id_to_sql(owner.user)?, count_to_sql(owner.serial)?],
            ),
            UploadFilter::ExpiredAt(now) => ("expires_at <= ?1", vec![now.0]),
            UploadFilter::All => ("1", Vec::new()),
        };
        let sql = format!("DELETE FROM uploads WHERE {condition} RETURNING id");
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(values), |row| row.get::<_, i64>(0))?;
        rows.map(|id| id_from_sql(id?)).collect()
    }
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
