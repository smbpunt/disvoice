//! Chat messages, their mentions, their pin and unread counts.

mod content;
mod mentions;
mod notes;
mod read_state;

pub(in crate::storage) use mentions::insert_spans;

use std::sync::Arc;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, FeatureState, MessageBody, MessageContent, MessageId,
    Nickname, PinState, QuotedContent, Reply, Timestamp,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{SqliteStore, decode, id_from_sql, id_to_sql, link_previews, search};
use crate::chat::{
    MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter, Resolution,
};
use crate::link_preview::frame;
use crate::rights::{HistoryFloor, Powers, Roles, Viewer};
use crate::roles::RolesReader;
use crate::storage::StoreError;

/// Columns of a message with the current nickname of its author, its
/// mentions (`@tous`, then the identifiers separated by commas) and the
/// message it quotes (`q`, absent if deleted), with the current
/// nickname of its author, then its pin, its files (a JSON list, `''`
/// text for a message of files only), the name of the first file of the
/// quoted message, and the mention spans of the message and of the quoted
/// message (JSON lists, with the current nickname of each identity, F281),
/// the current picture of the author (F300), its shown link preview as one
/// JSON object (written as `PREVIEW_JSON` of `link_previews.rs`), and the
/// notes of a playback of the message and of the quoted message (JSON
/// objects in the shape of the protocol, F539).
/// A quoted message from another
/// channel (inconsistent database) is read as absent: it would not be judged
/// with the policy of its own channel.
pub(super) const MESSAGE_COLUMNS: &str = "SELECT m.id, m.channel_id, m.author_id, u.nickname,
     m.body, m.created_at, m.edited_at, m.mentions_everyone,
     (SELECT group_concat(mm.user_id) FROM message_mentions mm WHERE mm.message_id = m.id),
     m.reply_to, q.author_id, qu.nickname, q.body,
     EXISTS (SELECT 1 FROM pins p WHERE p.message_id = m.id),
     (SELECT json_group_array(json_object('id', a.id, 'name', a.name, 'size', a.size,
         'kind', CASE WHEN a.format IS NULL THEN json_object('type', 'file')
         ELSE json_object('type', 'image', 'format', a.format, 'width', a.width,
                          'height', a.height) END) ORDER BY a.rank)
         FROM attachments a WHERE a.message_id = m.id),
     (SELECT a.name FROM attachments a WHERE a.message_id = q.id ORDER BY a.rank LIMIT 1),
     (SELECT json_group_array(json_object('start', s.start, 'length', s.length,
         'user_id', s.user_id, 'nickname', su.nickname) ORDER BY s.rank)
         FROM mention_spans s JOIN users su ON su.id = s.user_id WHERE s.message_id = m.id),
     (SELECT json_group_array(json_object('start', s.start, 'length', s.length,
         'user_id', s.user_id, 'nickname', su.nickname) ORDER BY s.rank)
         FROM mention_spans s JOIN users su ON su.id = s.user_id WHERE s.message_id = q.id),
     u.avatar_id,
     (SELECT json_object('url', lp.url, 'address', lp.address,
         'host', lp.host, 'kind', lp.kind, 'site_name', lp.site_name, 'title', lp.title,
         'description', lp.description, 'author', lp.author, 'loaded_at', lp.loaded_at,
         'thumbnail_id', lp.thumbnail_id, 'thumbnail_hash', lp.thumbnail_hash,
         'thumbnail_size', (SELECT b.size FROM blobs b WHERE b.hash = lp.thumbnail_hash),
         'thumbnail_width', lp.thumbnail_width, 'thumbnail_height', lp.thumbnail_height,
         'picture_id', lp.picture_id, 'picture_hash', lp.picture_hash,
         'picture_size', (SELECT b.size FROM blobs b WHERE b.hash = lp.picture_hash),
         'picture_width', lp.picture_width, 'picture_height', lp.picture_height)
         FROM link_previews lp WHERE lp.message_id = m.id AND lp.state = 'shown'),
     (SELECT CASE WHEN n.playlist_id IS NULL
         THEN json_object('media', n.media, 'video_id', n.video_id, 'title', n.title,
                          'outcome', n.outcome)
         ELSE json_object('media', n.media, 'playlist_id', n.playlist_id, 'title', n.title,
                          'added', n.added) END
         FROM playback_notes n WHERE n.message_id = m.id),
     (SELECT CASE WHEN n.playlist_id IS NULL
         THEN json_object('media', n.media, 'video_id', n.video_id, 'title', n.title,
                          'outcome', n.outcome)
         ELSE json_object('media', n.media, 'playlist_id', n.playlist_id, 'title', n.title,
                          'added', n.added) END
         FROM playback_notes n WHERE n.message_id = q.id)
     FROM messages m JOIN users u ON u.id = m.author_id
     LEFT JOIN messages q ON q.id = m.reply_to AND q.channel_id = m.channel_id
     LEFT JOIN users qu ON qu.id = q.author_id";

/// Message read from the database, mentions included.
pub(super) struct MessageRow {
    id: i64,
    channel: i64,
    author: i64,
    nickname: String,
    body: String,
    created_at: i64,
    edited_at: Option<i64>,
    everyone: bool,
    mentioned: Option<String>,
    reply_to: Option<i64>,
    quoted: Option<QuotedRow>,
    pinned: bool,
    attachments: String,
    spans: String,
    avatar: Option<String>,
    preview: Option<String>,
    note: Option<String>,
}

/// Quoted message read from the database: author, current nickname, text,
/// name of its first file, mention spans and note of a playback.
struct QuotedRow {
    author: i64,
    nickname: String,
    body: String,
    attachment: Option<String>,
    spans: String,
    note: Option<String>,
}

pub(super) fn read_row(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        id: row.get(0)?,
        channel: row.get(1)?,
        author: row.get(2)?,
        nickname: row.get(3)?,
        body: row.get(4)?,
        created_at: row.get(5)?,
        edited_at: row.get(6)?,
        everyone: row.get(7)?,
        mentioned: row.get(8)?,
        reply_to: row.get(9)?,
        quoted: match (row.get(10)?, row.get(11)?, row.get(12)?) {
            (Some(author), Some(nickname), Some(body)) => Some(QuotedRow {
                author,
                nickname,
                body,
                attachment: row.get(15)?,
                spans: row.get(17)?,
                note: row.get(21)?,
            }),
            _ => None,
        },
        pinned: row.get(13)?,
        attachments: row.get(14)?,
        spans: row.get(16)?,
        avatar: row.get(18)?,
        preview: row.get(19)?,
        note: row.get(20)?,
    })
}

/// History floor as an SQLite integer.
pub(super) fn floor_to_sql(floor: HistoryFloor) -> Result<i64, StoreError> {
    decode(i64::try_from(floor.get()))
}

/// Quoted message as in the database: `unavailable` if it is deleted.
fn reply_from_sql(
    reply_to: Option<i64>,
    quoted: Option<QuotedRow>,
) -> Result<Option<Reply>, StoreError> {
    let Some(message_id) = reply_to else {
        return Ok(None);
    };
    let Some(quoted) = quoted else {
        return Ok(Some(Reply::Unavailable));
    };
    Ok(Some(Reply::Available {
        message_id: id_from_sql(message_id)?,
        author_id: id_from_sql(quoted.author)?,
        author_nickname: decode(Nickname::new(quoted.nickname))?,
        content: match quoted.note {
            Some(note) => QuotedContent::Playback(content::note(&note)?),
            None => content::quoted(quoted.body, quoted.attachment, &quoted.spans)?,
        },
    }))
}

/// What a message is completed with, beside its row.
pub(super) struct Surroundings {
    /// Are the link previews shown?
    previews: FeatureState,
    /// Where the role of each author is.
    roles: Arc<Roles>,
}

impl SqliteStore {
    /// What the messages read now are completed with.
    pub(super) fn surroundings(&self) -> Result<Surroundings, StoreError> {
        Ok(Surroundings {
            previews: self.preview_state()?,
            roles: self.roles_now()?,
        })
    }
}

impl MessageRow {
    /// Its text and its files, or its note, taken out of the row.
    pub(super) fn take_content(&mut self) -> Result<MessageContent, StoreError> {
        match self.note.take() {
            Some(note) => Ok(MessageContent::Playback(content::note(&note)?)),
            None => {
                let body = std::mem::take(&mut self.body);
                content::message(body, &self.attachments, &self.spans)
            }
        }
    }
}

/// The message of `row`, with the highest role of its author, and its preview
/// while the previews are enabled and the message still fits in a frame with
/// it.
pub(super) fn message_from_row(
    mut row: MessageRow,
    around: &Surroundings,
) -> Result<ChatMessage, StoreError> {
    let preview = match around.previews {
        FeatureState::Enabled => row.preview.as_deref(),
        FeatureState::Disabled => None,
    };
    let preview = preview.map(link_previews::preview_from_json).transpose()?;
    let author_id = id_from_sql(row.author)?;
    let author_role = around.roles.highest_of(author_id);
    let author_role = author_role
        .ok_or_else(|| StoreError::Corrupt(format!("author {author_id} without a role")))?;
    let content = row.take_content()?;
    let mut message = ChatMessage {
        id: id_from_sql(row.id)?,
        channel_id: id_from_sql(row.channel)?,
        author_id,
        author_role,
        author_nickname: decode(Nickname::new(row.nickname))?,
        author_avatar: decode(row.avatar.map(AvatarId::new).transpose())?,
        content,
        created_at: Timestamp(row.created_at),
        edited_at: row.edited_at.map(Timestamp),
        mentions: mentions::from_sql(row.everyone, row.mentioned)?,
        reply: reply_from_sql(row.reply_to, row.quoted)?,
        pin: if row.pinned {
            PinState::Pinned
        } else {
            PinState::Unpinned
        },
        link_preview: None,
    };
    if let Some((url, preview)) = preview {
        message.link_preview = preview.link_preview(&url);
        if !frame::fits(&message) {
            message.link_preview = None;
        }
    }
    Ok(message)
}

impl MessageReader for SqliteStore {
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError> {
        let sql = format!("{MESSAGE_COLUMNS} WHERE m.id = ?1");
        let row = self
            .connection
            .query_row(&sql, [id_to_sql(id)?], read_row)
            .optional()?;
        let around = self.surroundings()?;
        row.map(|row| message_from_row(row, &around)).transpose()
    }

    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        let sql = format!(
            "{MESSAGE_COLUMNS} WHERE m.channel_id = ?1 AND (?2 IS NULL OR m.id < ?2)
             AND m.id > ?3 ORDER BY m.id DESC LIMIT ?4"
        );
        let before = before.map(id_to_sql).transpose()?;
        let floor = floor_to_sql(floor.unwrap_or_default())?;
        let limit = decode(i64::try_from(limit))?;
        let mut statement = self.connection.prepare(&sql)?;
        let channel = id_to_sql(channel)?;
        let rows = statement.query_map(params![channel, before, floor, limit], read_row)?;
        let around = self.surroundings()?;
        rows.map(|row| message_from_row(row?, &around)).collect()
    }

    fn messages_after(
        &self,
        channel: ChannelId,
        after: MessageId,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        let sql = format!(
            "{MESSAGE_COLUMNS} WHERE m.channel_id = ?1 AND m.id > ?2 AND m.id > ?3
             ORDER BY m.id ASC LIMIT ?4"
        );
        let floor = floor_to_sql(floor.unwrap_or_default())?;
        let limit = decode(i64::try_from(limit))?;
        let mut statement = self.connection.prepare(&sql)?;
        let (channel, after) = (id_to_sql(channel)?, id_to_sql(after)?);
        let rows = statement.query_map(params![channel, after, floor, limit], read_row)?;
        let around = self.surroundings()?;
        rows.map(|row| message_from_row(row?, &around)).collect()
    }
}

/// Writes the row of a message, in the transaction opened by the caller;
/// returns its identifier.
fn insert_row(transaction: &Connection, draft: &MessageDraft) -> Result<i64, StoreError> {
    transaction.execute(
        "INSERT INTO messages (channel_id, author_id, body, created_at, reply_to)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            id_to_sql(draft.channel_id)?,
            id_to_sql(draft.author_id)?,
            content::body_to_sql(draft.body.as_ref()),
            draft.created_at.0,
            draft.reply_to.map(id_to_sql).transpose()?
        ],
    )?;
    Ok(transaction.last_insert_rowid())
}

impl MessageWriter for SqliteStore {
    /// The message and its indexed words (F221) are written together.
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError> {
        let transaction = self.connection.savepoint()?;
        let id = insert_row(&transaction, draft)?;
        search::index(&transaction, id, content::body_to_sql(draft.body.as_ref()))?;
        transaction.commit()?;
        id_from_sql(id)
    }

    /// The text and its indexed words (F224), names of the files included
    /// (F245), change together; the spans of the old text go.
    fn update_message(
        &mut self,
        id: MessageId,
        body: Option<&MessageBody>,
        edited_at: Timestamp,
    ) -> Result<(), StoreError> {
        let id = id_to_sql(id)?;
        let transaction = self.connection.savepoint()?;
        transaction.execute(
            "UPDATE messages SET body = ?2, edited_at = ?3 WHERE id = ?1",
            params![id, content::body_to_sql(body), edited_at.0],
        )?;
        // The spans of the old text no longer fit the new one: they are
        // written again by `set_mentions`, in the same transaction.
        transaction.execute("DELETE FROM mention_spans WHERE message_id = ?1", [id])?;
        search::refresh(&transaction, id)?;
        transaction.commit()?;
        Ok(())
    }

    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError> {
        // Its mentions, its spans, its reactions, its pin and its note leave
        // with it (ON DELETE CASCADE), its indexed words through a trigger
        // (F224).
        self.connection
            .execute("DELETE FROM messages WHERE id = ?1", [id_to_sql(id)?])?;
        Ok(())
    }

    fn set_mentions(&mut self, id: MessageId, resolution: &Resolution) -> Result<(), StoreError> {
        let transaction = self.connection.savepoint()?;
        mentions::write(&transaction, id_to_sql(id)?, resolution)?;
        transaction.commit()?;
        Ok(())
    }
}

impl MentionDirectory for SqliteStore {
    fn mention_profiles(&self) -> Result<Vec<MentionProfile>, StoreError> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT id, nickname, history_floor FROM users ORDER BY id")?;
        let roles = self.roles_now()?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, nickname, floor) = row?;
            let user_id = id_from_sql(id)?;
            let powers = roles.powers_of(user_id).unwrap_or(Powers::NONE);
            let floor = HistoryFloor::new(decode(u64::try_from(floor))?);
            Ok(MentionProfile {
                user_id,
                nickname: decode(Nickname::new(nickname))?,
                viewer: Viewer::new(powers, floor),
            })
        })
        .collect()
    }
}
