//! Pending uploads (migrations 0009, 0011, 0016, 0020, 0025): what they are for, the
//! announced file, and the contents received with their signature.

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, BackgroundDimensions, BackgroundFormat, FileName, FileSize,
    PixelSize, ThumbnailSize, Timestamp, UploadContent, UploadId, UploadSpec,
};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};

use super::files::{count_to_sql, format_from_sql, format_to_sql, optional_hash, unsigned};
use super::{SqliteStore, decode, id_from_sql, id_to_sql, size_from_sql};
use crate::files::{
    BlobHash, Destination, Part, PendingUpload, Signature, UploadDraft, UploadFilter, UploadReader,
    UploadWriter,
};
use crate::rights::SessionKey;
use crate::storage::StoreError;

const UPLOAD_COLUMNS: &str = "SELECT id, user_id, session, expires_at, target, channel_id, name,
     size, format, width, height, thumbnail_size, file_hash, thumbnail_hash, file_signature
     FROM uploads";

/// Upload row: identifiers and end of life, then the destination, then the
/// announced file, then the contents and the signature.
type UploadRow = (
    [i64; 4],
    (String, Option<i64>),
    (String, i64, Option<String>),
    [Option<i64>; 3],
    ([Option<String>; 2], Option<String>),
);

fn read_upload(row: &Row<'_>) -> rusqlite::Result<UploadRow> {
    Ok((
        [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?],
        (row.get(4)?, row.get(5)?),
        (row.get(6)?, row.get(7)?, row.get(8)?),
        [row.get(9)?, row.get(10)?, row.get(11)?],
        ([row.get(12)?, row.get(13)?], row.get(14)?),
    ))
}

/// Destination of an upload as written in `uploads.target` and
/// `uploads.channel_id`.
fn destination_to_sql(destination: Destination) -> Result<(&'static str, Option<i64>), StoreError> {
    match destination {
        Destination::Channel(channel) => Ok(("channel", Some(id_to_sql(channel)?))),
        Destination::GifLibrary => Ok(("gif_library", None)),
        Destination::Avatar => Ok(("avatar", None)),
        Destination::ServerPhoto => Ok(("server_photo", None)),
        Destination::ThemeBackground => Ok(("theme_background", None)),
    }
}

fn destination_from_sql(
    (target, channel): (String, Option<i64>),
) -> Result<Destination, StoreError> {
    match (target.as_str(), channel) {
        ("channel", Some(channel)) => Ok(Destination::Channel(id_from_sql(channel)?)),
        ("gif_library", None) => Ok(Destination::GifLibrary),
        ("avatar", None) => Ok(Destination::Avatar),
        ("server_photo", None) => Ok(Destination::ServerPhoto),
        ("theme_background", None) => Ok(Destination::ThemeBackground),
        (other, _) => Err(StoreError::Corrupt(format!(
            "invalid upload target: {other}"
        ))),
    }
}

/// Signature of a received file as written in `uploads.file_signature`.
fn signature_to_sql(signature: Signature) -> Option<&'static str> {
    match signature {
        Signature::Gif => Some("gif"),
        Signature::Png => Some("png"),
        Signature::Jpeg => Some("jpeg"),
        Signature::Webp => Some("webp"),
        Signature::Other => None,
    }
}

fn signature_from_sql(text: Option<String>) -> Result<Signature, StoreError> {
    match text.as_deref() {
        None => Ok(Signature::Other),
        Some("gif") => Ok(Signature::Gif),
        Some("png") => Ok(Signature::Png),
        Some("jpeg") => Ok(Signature::Jpeg),
        Some("webp") => Ok(Signature::Webp),
        Some(other) => Err(StoreError::Corrupt(format!("unknown signature: {other}"))),
    }
}

fn content_from_sql(
    destination: Destination,
    format: Option<String>,
    [width, height, thumbnail]: [Option<i64>; 3],
) -> Result<UploadContent, StoreError> {
    match destination {
        Destination::Avatar | Destination::ServerPhoto => {
            return avatar_from_sql(format, [width, height, thumbnail]);
        }
        Destination::ThemeBackground => {
            return background_from_sql(format, [width, height, thumbnail]);
        }
        Destination::Channel(_) | Destination::GifLibrary => {}
    }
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

/// A picture, of a member or of the server: a square PNG, JPEG or WebP,
/// without thumbnail.
fn avatar_from_sql(
    format: Option<String>,
    [width, height, thumbnail]: [Option<i64>; 3],
) -> Result<UploadContent, StoreError> {
    match (format, width, height, thumbnail) {
        (Some(format), Some(width), Some(height), None) if width == height => {
            Ok(UploadContent::Avatar {
                format: decode(AvatarFormat::try_from(format_from_sql(&format)?))?,
                side: decode(AvatarPixels::new(unsigned(width)?))?,
            })
        }
        _ => Err(StoreError::Corrupt("inconsistent profile picture".into())),
    }
}

/// The background image of a theme: a PNG or JPEG, without thumbnail.
fn background_from_sql(
    format: Option<String>,
    [width, height, thumbnail]: [Option<i64>; 3],
) -> Result<UploadContent, StoreError> {
    match (format, width, height, thumbnail) {
        (Some(format), Some(width), Some(height), None) => Ok(UploadContent::Background {
            format: decode(BackgroundFormat::try_from(format_from_sql(&format)?))?,
            dimensions: decode(BackgroundDimensions::new(
                unsigned(width)?,
                unsigned(height)?,
            ))?,
        }),
        _ => Err(StoreError::Corrupt("inconsistent background image".into())),
    }
}

fn upload_from_row(row: UploadRow) -> Result<PendingUpload, StoreError> {
    let (
        [id, user, session, expires_at],
        destination,
        (name, size, format),
        dimensions,
        ([file, thumbnail], signature),
    ) = row;
    let destination = destination_from_sql(destination)?;
    Ok(PendingUpload {
        id: id_from_sql(id)?,
        owner: SessionKey {
            user: id_from_sql(user)?,
            serial: unsigned(session)?,
        },
        destination,
        spec: UploadSpec {
            name: decode(FileName::new(name))?,
            size: decode(FileSize::new(unsigned(size)?))?,
            content: content_from_sql(destination, format, dimensions)?,
        },
        file: optional_hash(file)?,
        signature: signature_from_sql(signature)?,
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

    fn uploads(&self) -> Result<Vec<PendingUpload>, StoreError> {
        let mut statement = self.connection.prepare_cached(UPLOAD_COLUMNS)?;
        let rows = statement.query_map([], read_upload)?;
        rows.map(|row| upload_from_row(row?)).collect()
    }

    fn pending_count(&self, owner: SessionKey) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM uploads WHERE user_id = ?1 AND session = ?2",
            params![id_to_sql(owner.user)?, count_to_sql(owner.serial)?],
            |row| row.get(0),
        )?;
        size_from_sql(count)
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
            UploadContent::Background { format, dimensions } => (
                Some(format_to_sql(format.into())),
                Some(count_to_sql(dimensions.width().get())?),
                Some(count_to_sql(dimensions.height().get())?),
                None,
            ),
        };
        let (target, channel) = destination_to_sql(draft.destination)?;
        self.connection.execute(
            "INSERT INTO uploads (user_id, session, target, channel_id, name, size, format,
                                  width, height, thumbnail_size, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id_to_sql(draft.owner.user)?,
                count_to_sql(draft.owner.serial)?,
                target,
                channel,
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
    ) -> Result<bool, StoreError> {
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "INSERT INTO blobs (hash, size) VALUES (?1, ?2) ON CONFLICT (hash) DO NOTHING",
            params![hash.as_str(), count_to_sql(size)?],
        )?;
        let id = id_to_sql(id)?;
        let recorded = match part {
            Part::File => transaction.execute(
                "UPDATE uploads SET file_hash = ?2, file_signature = ?3
                 WHERE id = ?1 AND file_hash IS NULL",
                params![id, hash.as_str(), signature_to_sql(signature)],
            )?,
            Part::Thumbnail => transaction.execute(
                "UPDATE uploads SET thumbnail_hash = ?2 WHERE id = ?1 AND thumbnail_hash IS NULL",
                params![id, hash.as_str()],
            )?,
        };
        transaction.commit()?;
        Ok(recorded > 0)
    }

    fn remove_uploads(&mut self, which: UploadFilter) -> Result<Vec<UploadId>, StoreError> {
        let (condition, values) = match which {
            UploadFilter::One(id) => ("id = ?1", vec![id_to_sql(id)?]),
            UploadFilter::Session(owner) => (
                "user_id = ?1 AND session = ?2",
                vec![id_to_sql(owner.user)?, count_to_sql(owner.serial)?],
            ),
            UploadFilter::ExpiredAt(now) => ("expires_at <= ?1", vec![now.0]),
            UploadFilter::Departure { user, channel } => (
                "user_id = ?1 AND channel_id = ?2",
                vec![id_to_sql(user)?, id_to_sql(channel)?],
            ),
            UploadFilter::All => ("1", Vec::new()),
        };
        let sql = format!("DELETE FROM uploads WHERE {condition} RETURNING id");
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(values), |row| row.get::<_, i64>(0))?;
        rows.map(|id| id_from_sql(id?)).collect()
    }
}
