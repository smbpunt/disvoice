//! The GIF library (migration 0011): its pages, its GIFs, what enters it
//! and what its admins change. The references of its contents are counted
//! by triggers, as long as a GIF is not removed. An identifier is drawn by
//! SQLite (`randomblob`), unrelated to the file, its content or its rank.

use disvoice_protocol::{FileSize, GifId, GifItem, GifName, MessageId, PixelSize};
use disvoice_text::Query;
use rusqlite::{OptionalExtension, Row, params};

use super::files::format_to_sql;
use super::{SqliteStore, decode, id_to_sql, search};
use crate::chat::{Contents, StoredGif};
use crate::files::BlobHash;
use crate::gifs::{
    DepositStore, GifContent, GifEntry, GifIntake, LibraryAdmin, Position, Presence, Ranked,
    Removed,
};
use crate::storage::StoreError;

/// A new identifier of the library: 32 random hexadecimal characters.
const NEW_ID: &str = "lower(hex(randomblob(16)))";

fn count(value: u64) -> Result<i64, StoreError> {
    decode(i64::try_from(value))
}

fn unsigned(value: i64) -> Result<u64, StoreError> {
    decode(u64::try_from(value))
}

fn hash(text: &str) -> Result<BlobHash, StoreError> {
    BlobHash::parse(text).ok_or_else(|| StoreError::Corrupt(format!("invalid hash: {text}")))
}

/// Columns of a GIF as the clients see it, then its number of sends.
const ITEM_COLUMNS: &str = "public_id, name, size, width, height, sends";

type ItemRow = (String, String, [i64; 4]);

fn read_item(row: &Row<'_>) -> rusqlite::Result<ItemRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
    ))
}

fn ranked_from(row: ItemRow) -> Result<Ranked, StoreError> {
    let (id, name, [size, width, height, sends]) = row;
    Ok(Ranked {
        item: GifItem {
            id: decode(GifId::new(id))?,
            name: decode(GifName::new(name))?,
            size: decode(FileSize::new(unsigned(size)?))?,
            width: decode(PixelSize::new(unsigned(width)?))?,
            height: decode(PixelSize::new(unsigned(height)?))?,
        },
        sends: unsigned(sends)?,
    })
}

impl SqliteStore {
    /// At most `wanted` GIFs of the library after `after`, the most sent
    /// first, then by identifier; with `query`, only those whose name
    /// matches it (F221).
    pub(crate) fn library_page(
        &self,
        after: Option<&Position>,
        query: Option<&Query>,
        wanted: usize,
    ) -> Result<Vec<Ranked>, StoreError> {
        let sql = format!(
            "SELECT {ITEM_COLUMNS} FROM gifs
             WHERE removed = 0
               AND (?1 IS NULL OR sends < ?1 OR (sends = ?1 AND public_id > ?2))
             ORDER BY sends DESC, public_id"
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let sends = after.map(|place| count(place.sends)).transpose()?;
        let id = after.map(|place| place.id.as_str().to_owned());
        let mut rows = statement.query(params![sends, id])?;
        let mut found = Vec::new();
        while found.len() < wanted {
            let Some(row) = rows.next()? else { break };
            let read = read_item(row)?;
            if query.is_none_or(|query| query.matches(&read.1)) {
                found.push(ranked_from(read)?);
            }
        }
        Ok(found)
    }

    /// GIF `id` of the library, with its contents; `None` if unknown or
    /// removed.
    pub(crate) fn library_gif(&self, id: &GifId) -> Result<Option<GifContent>, StoreError> {
        let sql = format!(
            "SELECT {ITEM_COLUMNS}, hash, thumbnail FROM gifs
             WHERE public_id = ?1 AND removed = 0"
        );
        let row = self
            .connection
            .query_row(&sql, [id.as_str()], |row| {
                Ok((
                    read_item(row)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                ))
            })
            .optional()?;
        row.map(|(item, file, thumbnail)| {
            Ok(GifContent {
                item: ranked_from(item)?.item,
                file: hash(&file)?,
                thumbnail: hash(&thumbnail)?,
            })
        })
        .transpose()
    }

    /// Bytes of the contents of the library on the disk, each content once
    /// (F253).
    pub(crate) fn library_bytes(&self) -> Result<u64, StoreError> {
        let sum: i64 = self.connection.query_row(
            "SELECT COALESCE(SUM(size), 0) FROM blobs WHERE hash IN (
                SELECT hash FROM gifs WHERE removed = 0
                UNION SELECT thumbnail FROM gifs WHERE removed = 0)",
            [],
            |row| row.get(0),
        )?;
        unsigned(sum)
    }

    /// Makes `gif` the only file of message `message`, if it is still in the
    /// library and its contents still there; the indexed words of the
    /// message follow (F245).
    pub(super) fn insert_gif_file(
        &mut self,
        message: MessageId,
        gif: &StoredGif,
    ) -> Result<Contents, StoreError> {
        let entry = &gif.entry;
        let message = id_to_sql(message)?;
        let transaction = self.connection.savepoint()?;
        let inserted = transaction.execute(
            "INSERT INTO attachments (message_id, rank, name, size, format, width, height,
                                      blob, thumbnail)
             SELECT ?1, 0, ?2, ?3, ?4, ?5, ?6, ?7, ?8
             WHERE EXISTS (SELECT 1 FROM blobs WHERE hash = ?7)
               AND EXISTS (SELECT 1 FROM blobs WHERE hash = ?8)
               AND EXISTS (SELECT 1 FROM gifs WHERE hash = ?7 AND removed = 0)",
            params![
                message,
                gif.name.as_str(),
                count(entry.size.get())?,
                format_to_sql(disvoice_protocol::ImageFormat::Gif),
                count(entry.width.get())?,
                count(entry.height.get())?,
                entry.file.as_str(),
                entry.thumbnail.as_str()
            ],
        )?;
        if inserted != 1 {
            return Ok(Contents::Gone);
        }
        search::refresh(&transaction, message)?;
        transaction.commit()?;
        Ok(Contents::Present)
    }

    /// Inserts `entry` with `sends`, or applies `on_conflict` to the GIF of
    /// the same content.
    fn upsert_gif(
        &mut self,
        entry: &GifEntry,
        sends: u64,
        on_conflict: &str,
    ) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO gifs (public_id, name, hash, thumbnail, size, width, height, sends)
             VALUES ({NEW_ID}, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (hash) DO {on_conflict}"
        );
        self.connection.execute(
            &sql,
            params![
                entry.name.as_str(),
                entry.file.as_str(),
                entry.thumbnail.as_str(),
                count(entry.size.get())?,
                count(entry.width.get())?,
                count(entry.height.get())?,
                count(sends)?
            ],
        )?;
        Ok(())
    }
}

/// Did an update reach a GIF of the library?
fn presence(changed: usize) -> Presence {
    if changed == 0 {
        Presence::Missing
    } else {
        Presence::Found
    }
}

impl GifIntake for SqliteStore {
    fn admit_gif(&mut self, entry: &GifEntry) -> Result<(), StoreError> {
        self.upsert_gif(entry, 1, "UPDATE SET sends = sends + 1 WHERE removed = 0")
    }
}

impl LibraryAdmin for SqliteStore {
    fn import_gif(&mut self, entry: &GifEntry, removed: Removed) -> Result<(), StoreError> {
        let on_conflict = match removed {
            Removed::Revive => {
                "UPDATE SET name = excluded.name, thumbnail = excluded.thumbnail,
                    size = excluded.size, width = excluded.width, height = excluded.height,
                    removed = 0
                 WHERE removed = 1"
            }
            Removed::StaysOut => "NOTHING",
        };
        self.upsert_gif(entry, 0, on_conflict)
    }

    fn rename_gif(&mut self, id: &GifId, name: &GifName) -> Result<Presence, StoreError> {
        let changed = self.connection.execute(
            "UPDATE gifs SET name = ?2 WHERE public_id = ?1 AND removed = 0",
            params![id.as_str(), name.as_str()],
        )?;
        Ok(presence(changed))
    }

    fn remove_gif(&mut self, id: &GifId) -> Result<Presence, StoreError> {
        let changed = self.connection.execute(
            "UPDATE gifs SET removed = 1 WHERE public_id = ?1 AND removed = 0",
            [id.as_str()],
        )?;
        Ok(presence(changed))
    }
}

impl DepositStore for SqliteStore {
    fn knows_gif(&self, file: &BlobHash) -> Result<bool, StoreError> {
        let known = self
            .connection
            .query_row(
                "SELECT 1 FROM gifs WHERE hash = ?1",
                [file.as_str()],
                |_| Ok(()),
            )
            .optional()?;
        Ok(known.is_some())
    }

    fn record_blob(&mut self, hash: &BlobHash, size: u64) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO blobs (hash, size) VALUES (?1, ?2) ON CONFLICT (hash) DO NOTHING",
            params![hash.as_str(), count(size)?],
        )?;
        Ok(())
    }
}
