//! Chat messages, their mentions, their pin and unread counts.

mod content;
mod mentions;

pub(in crate::storage) use mentions::insert_spans;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, MessageBody, MessageId, Nickname, PinState, Reply, Role,
    Timestamp, UnreadCount, UserId,
};
use rusqlite::{OptionalExtension, Row, params};

use super::layout::{audience_from_sql, history_from_sql};
use super::{SqliteStore, decode, id_from_sql, id_to_sql, search};
use crate::chat::{
    ChannelLookup, MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter,
    ReadStateStore, Resolution,
};
use crate::rights::{ChannelPolicy, HistoryFloor, Viewer};
use crate::storage::StoreError;

/// Columns of a message with the current nickname of its author, its
/// mentions (`@tous`, then the identifiers separated by commas) and the
/// message it quotes (`q`, absent if deleted), with the current
/// nickname of its author, then its pin, its files (a JSON list, `''`
/// text for a message of files only), the name of the first file of the
/// quoted message, and the mention spans of the message and of the quoted
/// message (JSON lists, with the current nickname of each identity, F281),
/// and the current picture of the author (F300).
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
     u.avatar_id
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
}

/// Quoted message read from the database: author, current nickname, text,
/// name of its first file and mention spans.
struct QuotedRow {
    author: i64,
    nickname: String,
    body: String,
    attachment: Option<String>,
    spans: String,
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
            }),
            _ => None,
        },
        pinned: row.get(13)?,
        attachments: row.get(14)?,
        spans: row.get(16)?,
        avatar: row.get(18)?,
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
        content: content::quoted(quoted.body, quoted.attachment, &quoted.spans)?,
    }))
}

pub(super) fn message_from_row(row: MessageRow) -> Result<ChatMessage, StoreError> {
    Ok(ChatMessage {
        id: id_from_sql(row.id)?,
        channel_id: id_from_sql(row.channel)?,
        author_id: id_from_sql(row.author)?,
        author_nickname: decode(Nickname::new(row.nickname))?,
        author_avatar: decode(row.avatar.map(AvatarId::new).transpose())?,
        content: content::message(row.body, &row.attachments, &row.spans)?,
        created_at: Timestamp(row.created_at),
        edited_at: row.edited_at.map(Timestamp),
        mentions: mentions::from_sql(row.everyone, row.mentioned)?,
        reply: reply_from_sql(row.reply_to, row.quoted)?,
        pin: if row.pinned {
            PinState::Pinned
        } else {
            PinState::Unpinned
        },
    })
}

impl ChannelLookup for SqliteStore {
    fn channel_policy(&self, id: ChannelId) -> Result<Option<ChannelPolicy>, StoreError> {
        let found: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT audience, history FROM channels WHERE id = ?1",
                [id_to_sql(id)?],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        found
            .map(|(audience, history)| {
                Ok(ChannelPolicy {
                    audience: audience_from_sql(&audience)?,
                    history: history_from_sql(&history)?,
                })
            })
            .transpose()
    }
}

impl MessageReader for SqliteStore {
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError> {
        let sql = format!("{MESSAGE_COLUMNS} WHERE m.id = ?1");
        let row = self
            .connection
            .query_row(&sql, [id_to_sql(id)?], read_row)
            .optional()?;
        row.map(message_from_row).transpose()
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
        rows.map(|row| message_from_row(row?)).collect()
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
        rows.map(|row| message_from_row(row?)).collect()
    }
}

impl MessageWriter for SqliteStore {
    /// The message and its indexed words (F221) are written together.
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError> {
        let transaction = self.connection.savepoint()?;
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
        let id = transaction.last_insert_rowid();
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
        // Its mentions, its spans, its reactions and its pin leave with it
        // (ON DELETE CASCADE), its indexed words through a trigger (F224).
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
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id, u.nickname, u.history_floor, a.public_key IS NOT NULL
             FROM users u LEFT JOIN admin_keys a ON a.public_key = u.public_key
             ORDER BY u.id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, bool>(3)?,
            ))
        })?;
        rows.map(|row| {
            let (id, nickname, floor, admin) = row?;
            let role = if admin { Role::Admin } else { Role::Member };
            let floor = HistoryFloor::new(decode(u64::try_from(floor))?);
            Ok(MentionProfile {
                user_id: id_from_sql(id)?,
                nickname: decode(Nickname::new(nickname))?,
                viewer: Viewer::new(role, floor),
            })
        })
        .collect()
    }
}

impl ReadStateStore for SqliteStore {
    fn last_read(&self, user: UserId, channel: ChannelId) -> Result<Option<MessageId>, StoreError> {
        let last: Option<i64> = self
            .connection
            .query_row(
                "SELECT last_read_message_id FROM read_states
                 WHERE user_id = ?1 AND channel_id = ?2",
                [id_to_sql(user)?, id_to_sql(channel)?],
                |row| row.get(0),
            )
            .optional()?;
        last.map(id_from_sql).transpose()
    }

    fn set_last_read(
        &mut self,
        user: UserId,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO read_states (user_id, channel_id, last_read_message_id)
             VALUES (?1, ?2, ?3)
             ON CONFLICT (user_id, channel_id)
             DO UPDATE SET last_read_message_id = excluded.last_read_message_id",
            params![id_to_sql(user)?, id_to_sql(channel)?, id_to_sql(message)?],
        )?;
        Ok(())
    }

    /// Same rule as `chat::is_unread`, in SQL: messages of others,
    /// after the last read and the arrival of the user; among
    /// them, those that mention them by `@nickname`, apart from those that
    /// mention everyone (F152), and apart again from those that
    /// reply to an existing message of the user without mentioning them
    /// (F215), like `chat::notice`.
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT m.channel_id, COUNT(*),
                    SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
                        WHERE mm.message_id = m.id AND mm.user_id = ?1)),
                    SUM(m.mentions_everyone),
                    SUM(NOT m.mentions_everyone AND NOT EXISTS (SELECT 1 FROM message_mentions mm
                        WHERE mm.message_id = m.id AND mm.user_id = ?1)
                        AND EXISTS (SELECT 1 FROM messages q
                        WHERE q.id = m.reply_to AND q.channel_id = m.channel_id
                        AND q.author_id = ?1))
             FROM messages m
             LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = m.channel_id
             WHERE m.author_id != ?1 AND m.id > ?2
               AND m.id > COALESCE(r.last_read_message_id, 0)
             GROUP BY m.channel_id ORDER BY m.channel_id",
        )?;
        let rows = statement.query_map(params![id_to_sql(user)?, floor_to_sql(floor)?], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        rows.map(|row| {
            let (channel, count, mentions, everyone, replies) = row?;
            Ok(UnreadCount {
                channel_id: id_from_sql(channel)?,
                count: decode(u64::try_from(count))?,
                mentions: decode(u64::try_from(mentions))?,
                everyone_mentions: decode(u64::try_from(everyone))?,
                replies: decode(u64::try_from(replies))?,
            })
        })
        .collect()
    }
}
