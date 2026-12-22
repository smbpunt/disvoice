//! Link previews (migration 0021): the message a preview is for, the
//! reuse of a recent one, the pictures served, the conditional write, and
//! the reading of a preview with its message (`MESSAGE_COLUMNS`, as one
//! JSON object).

use disvoice_protocol::{
    ChannelFormatting, MessageId, PreviewAddress, PreviewDescription, PreviewHost, PreviewLabel,
    PreviewPictureId, PreviewPixels, PreviewTitle, PreviewUrl, Timestamp,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::files::BlobHash;
use crate::link_preview::first_link_of;
use crate::link_preview::store::{
    PictureOwner, PreviewLookup, PreviewRemover, PreviewSubjects, PreviewWriter, Subject,
};
use crate::link_preview::stored::{PreviewState, StoredContent, StoredPicture, StoredPreview};
use crate::storage::StoreError;

/// A preview row (alias `lp`) as one JSON object, its pictures with the
/// size of their contents. `MESSAGE_COLUMNS` (`chat.rs`) writes the same
/// object.
const PREVIEW_JSON: &str = "json_object('url', lp.url, 'address', lp.address,
     'host', lp.host, 'kind', lp.kind, 'site_name', lp.site_name, 'title', lp.title,
     'description', lp.description, 'author', lp.author, 'loaded_at', lp.loaded_at,
     'thumbnail_id', lp.thumbnail_id, 'thumbnail_hash', lp.thumbnail_hash,
     'thumbnail_size', (SELECT b.size FROM blobs b WHERE b.hash = lp.thumbnail_hash),
     'thumbnail_width', lp.thumbnail_width, 'thumbnail_height', lp.thumbnail_height,
     'picture_id', lp.picture_id, 'picture_hash', lp.picture_hash,
     'picture_size', (SELECT b.size FROM blobs b WHERE b.hash = lp.picture_hash),
     'picture_width', lp.picture_width, 'picture_height', lp.picture_height)";

fn state_from_sql(state: &str) -> Result<PreviewState, StoreError> {
    match state {
        "shown" => Ok(PreviewState::Shown),
        "removed" => Ok(PreviewState::Removed),
        other => Err(StoreError::Corrupt(format!(
            "unknown preview state: {other}"
        ))),
    }
}

fn formatting_from_sql(text: &str) -> Result<ChannelFormatting, StoreError> {
    match text {
        "enabled" => Ok(ChannelFormatting::Enabled),
        "disabled" => Ok(ChannelFormatting::Disabled),
        other => Err(StoreError::Corrupt(format!("unknown formatting: {other}"))),
    }
}

fn corrupt(what: &str) -> StoreError {
    StoreError::Corrupt(format!("preview: {what}"))
}

/// Text field `key` of a preview object, absent when `null`.
fn text(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn number(object: &Map<String, Value>, key: &str) -> Option<u64> {
    object.get(key).and_then(Value::as_u64)
}

/// Picture `prefix` (`thumbnail`, `picture`) of a preview object.
fn picture(object: &Map<String, Value>, prefix: &str) -> Result<Option<StoredPicture>, StoreError> {
    let Some(id) = text(object, &format!("{prefix}_id")) else {
        return Ok(None);
    };
    let hash = text(object, &format!("{prefix}_hash")).and_then(|hash| BlobHash::parse(&hash));
    let size = number(object, &format!("{prefix}_size"));
    let side = |name: &str| number(object, &format!("{prefix}_{name}"));
    let (Some(hash), Some(size), Some(width), Some(height)) =
        (hash, size, side("width"), side("height"))
    else {
        return Err(corrupt("incomplete picture"));
    };
    Ok(Some(StoredPicture {
        id: decode(PreviewPictureId::new(id))?,
        hash,
        size,
        width: decode(PreviewPixels::new(width))?,
        height: decode(PreviewPixels::new(height))?,
    }))
}

fn content(object: &Map<String, Value>) -> Result<StoredContent, StoreError> {
    let label = |key: &str| text(object, key).map(PreviewLabel::new).transpose();
    let title = || {
        let title = text(object, "title").ok_or_else(|| corrupt("no title"))?;
        decode(PreviewTitle::new(title))
    };
    let thumbnail = picture(object, "thumbnail")?;
    match text(object, "kind").as_deref() {
        Some("page") => Ok(StoredContent::Page {
            site_name: decode(label("site_name"))?,
            title: title()?,
            description: decode(
                text(object, "description")
                    .map(PreviewDescription::new)
                    .transpose(),
            )?,
            thumbnail,
        }),
        Some("video") => Ok(StoredContent::Video {
            title: title()?,
            author: decode(label("author"))?,
            thumbnail,
        }),
        Some("image") => match (thumbnail, picture(object, "picture")?) {
            (Some(thumbnail), Some(picture)) => Ok(StoredContent::Image { thumbnail, picture }),
            (Some(_) | None, _) => Err(corrupt("image without its pictures")),
        },
        Some(_) | None => Err(corrupt("unknown kind")),
    }
}

/// A preview object read with `PREVIEW_JSON`: the link of its message and
/// the preview.
pub(super) fn preview_from_json(json: &str) -> Result<(PreviewUrl, StoredPreview), StoreError> {
    let value: Value = decode(serde_json::from_str(json))?;
    let object = value.as_object().ok_or_else(|| corrupt("not an object"))?;
    let required = |key: &str| text(object, key).ok_or_else(|| corrupt(key));
    let loaded_at = object.get("loaded_at").and_then(Value::as_i64);
    let preview = StoredPreview {
        address: decode(PreviewAddress::new(required("address")?))?,
        host: decode(PreviewHost::new(required("host")?))?,
        loaded_at: Timestamp(loaded_at.ok_or_else(|| corrupt("no load date"))?),
        content: content(object)?,
    };
    Ok((decode(PreviewUrl::new(required("url")?))?, preview))
}

fn kind_to_sql(content: &StoredContent) -> &'static str {
    match content {
        StoredContent::Page { .. } => "page",
        StoredContent::Video { .. } => "video",
        StoredContent::Image { .. } => "image",
    }
}

/// Texts of a content: site name, title, description, author.
type Texts<'a> = [Option<&'a str>; 4];

fn texts(content: &StoredContent) -> Texts<'_> {
    match content {
        StoredContent::Page {
            site_name,
            title,
            description,
            ..
        } => [
            site_name.as_ref().map(PreviewLabel::as_str),
            Some(title.as_str()),
            description.as_ref().map(PreviewDescription::as_str),
            None,
        ],
        StoredContent::Video { title, author, .. } => [
            None,
            Some(title.as_str()),
            None,
            author.as_ref().map(PreviewLabel::as_str),
        ],
        StoredContent::Image { .. } => [None; 4],
    }
}

/// Thumbnail and picture of a content.
fn pictures(content: &StoredContent) -> [Option<&StoredPicture>; 2] {
    match content {
        StoredContent::Page { thumbnail, .. } | StoredContent::Video { thumbnail, .. } => {
            [thumbnail.as_ref(), None]
        }
        StoredContent::Image { thumbnail, picture } => [Some(thumbnail), Some(picture)],
    }
}

fn record_blob(transaction: &Connection, picture: &StoredPicture) -> Result<(), StoreError> {
    transaction.execute(
        "INSERT INTO blobs (hash, size) VALUES (?1, ?2) ON CONFLICT (hash) DO NOTHING",
        params![picture.hash.as_str(), decode(i64::try_from(picture.size))?],
    )?;
    Ok(())
}

/// Columns of one picture: identifier, hash, width, height (at most 1,600
/// pixels, so always an SQLite integer).
type PictureColumns<'a> = (Option<&'a str>, Option<&'a str>, Option<i64>, Option<i64>);

fn picture_params(picture: Option<&StoredPicture>) -> PictureColumns<'_> {
    let side = |pixels: PreviewPixels| i64::try_from(pixels.get()).unwrap_or(i64::MAX);
    match picture {
        Some(picture) => (
            Some(picture.id.as_str()),
            Some(picture.hash.as_str()),
            Some(side(picture.width)),
            Some(side(picture.height)),
        ),
        None => (None, None, None, None),
    }
}

impl PreviewSubjects for SqliteStore {
    fn preview_subject(&self, id: MessageId) -> Result<Option<Subject>, StoreError> {
        let row: Option<(i64, String, String, Option<String>)> = self
            .connection
            .query_row(
                "SELECT m.channel_id, m.body, c.formatting, lp.state
                 FROM messages m JOIN channels c ON c.id = m.channel_id
                 LEFT JOIN link_previews lp ON lp.message_id = m.id
                 WHERE m.id = ?1",
                [id_to_sql(id)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((channel, body, formatting, state)) = row else {
            return Ok(None);
        };
        Ok(Some(Subject {
            channel: id_from_sql(channel)?,
            link: first_link_of(&body, formatting_from_sql(&formatting)?),
            preview: state.as_deref().map(state_from_sql).transpose()?,
        }))
    }
}

impl PreviewLookup for SqliteStore {
    fn reusable_preview(
        &self,
        address: &PreviewAddress,
        since: Timestamp,
    ) -> Result<Option<StoredPreview>, StoreError> {
        let sql = format!(
            "SELECT {PREVIEW_JSON} FROM link_previews lp
             WHERE lp.address = ?1 AND lp.state = 'shown' AND lp.loaded_at >= ?2
             ORDER BY lp.message_id DESC LIMIT 1"
        );
        let json: Option<String> = self
            .connection
            .query_row(&sql, params![address.as_str(), since.0], |row| row.get(0))
            .optional()?;
        json.map(|json| preview_from_json(&json).map(|(_, preview)| preview))
            .transpose()
    }

    fn preview_picture(&self, id: &PreviewPictureId) -> Result<Option<PictureOwner>, StoreError> {
        let row: Option<(i64, i64, String)> = self
            .connection
            .query_row(
                "SELECT lp.message_id, m.channel_id,
                        CASE WHEN lp.thumbnail_id = ?1 THEN lp.thumbnail_hash
                             ELSE lp.picture_hash END
                 FROM link_previews lp JOIN messages m ON m.id = lp.message_id
                 WHERE lp.state = 'shown' AND (lp.thumbnail_id = ?1 OR lp.picture_id = ?1)",
                [id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((message, channel, hash)) = row else {
            return Ok(None);
        };
        Ok(Some(PictureOwner {
            message: id_from_sql(message)?,
            channel: id_from_sql(channel)?,
            hash: BlobHash::parse(&hash).ok_or_else(|| corrupt("hash"))?,
        }))
    }

    fn holds_preview_pictures(&self, id: MessageId) -> Result<bool, StoreError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM link_previews WHERE message_id = ?1
                 AND (thumbnail_hash IS NOT NULL OR picture_hash IS NOT NULL))",
            [id_to_sql(id)?],
            |row| row.get(0),
        )?)
    }
}

impl PreviewWriter for SqliteStore {
    fn knows_blob(&self, hash: &BlobHash) -> Result<bool, StoreError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM blobs WHERE hash = ?1)",
            [hash.as_str()],
            |row| row.get(0),
        )?)
    }

    fn record_contents(&mut self, pictures: &[StoredPicture]) -> Result<(), StoreError> {
        for picture in pictures {
            record_blob(&self.connection, picture)?;
        }
        Ok(())
    }

    fn insert_preview(
        &mut self,
        id: MessageId,
        url: &PreviewUrl,
        preview: &StoredPreview,
    ) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        let [thumbnail, picture] = pictures(&preview.content);
        for stored in [thumbnail, picture].into_iter().flatten() {
            record_blob(&transaction, stored)?;
        }
        let [site_name, title, description, author] = texts(&preview.content);
        let (thumbnail_id, thumbnail_hash, thumbnail_width, thumbnail_height) =
            picture_params(thumbnail);
        let (picture_id, picture_hash, picture_width, picture_height) = picture_params(picture);
        transaction.execute(
            "INSERT INTO link_previews (message_id, state, url, address, host, kind, site_name,
                 title, description, author, loaded_at,
                 thumbnail_id, thumbnail_hash, thumbnail_width, thumbnail_height,
                 picture_id, picture_hash, picture_width, picture_height)
             VALUES (?1, 'shown', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                     ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                id_to_sql(id)?,
                url.as_str(),
                preview.address.as_str(),
                preview.host.as_str(),
                kind_to_sql(&preview.content),
                site_name,
                title,
                description,
                author,
                preview.loaded_at.0,
                thumbnail_id,
                thumbnail_hash,
                thumbnail_width,
                thumbnail_height,
                picture_id,
                picture_hash,
                picture_width,
                picture_height
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }
}

impl PreviewRemover for SqliteStore {
    fn remove_preview(&mut self, id: MessageId) -> Result<(), StoreError> {
        // The trigger on the hashes gives back the references of the
        // pictures; the checks of migration 0021 refuse any text left.
        self.connection.execute(
            "UPDATE link_previews SET state = 'removed', address = NULL, host = NULL,
                 kind = NULL, site_name = NULL, title = NULL, description = NULL,
                 author = NULL, loaded_at = NULL,
                 thumbnail_id = NULL, thumbnail_hash = NULL, thumbnail_width = NULL,
                 thumbnail_height = NULL, picture_id = NULL, picture_hash = NULL,
                 picture_width = NULL, picture_height = NULL
             WHERE message_id = ?1",
            [id_to_sql(id)?],
        )?;
        Ok(())
    }

    fn forget_preview(&mut self, id: MessageId) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM link_previews WHERE message_id = ?1",
            [id_to_sql(id)?],
        )?;
        Ok(())
    }
}
