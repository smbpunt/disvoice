//! Messages de chat et non-lus.

use disvoice_protocol::{
    ChannelId, ChatMessage, MessageBody, MessageId, Nickname, Timestamp, UnreadCount, UserId,
};
use rusqlite::{OptionalExtension, Row, params};

use super::layout::{audience_from_sql, history_from_sql};
use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::chat::{ChannelLookup, MessageDraft, MessageReader, MessageWriter, ReadStateStore};
use crate::rights::{ChannelPolicy, HistoryFloor};
use crate::storage::StoreError;

/// Colonnes d'un message avec le pseudo courant de son auteur.
const MESSAGE_COLUMNS: &str = "SELECT m.id, m.channel_id, m.author_id, u.nickname, m.body,
     m.created_at, m.edited_at FROM messages m JOIN users u ON u.id = m.author_id";

type MessageRow = (i64, i64, i64, String, String, i64, Option<i64>);

fn read_row(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

/// Plancher d'historique en entier SQLite.
fn floor_to_sql(floor: HistoryFloor) -> Result<i64, StoreError> {
    decode(i64::try_from(floor.get()))
}

fn message_from_row(row: MessageRow) -> Result<ChatMessage, StoreError> {
    let (id, channel, author, nickname, body, created_at, edited_at) = row;
    Ok(ChatMessage {
        id: id_from_sql(id)?,
        channel_id: id_from_sql(channel)?,
        author_id: id_from_sql(author)?,
        author_nickname: decode(Nickname::new(nickname))?,
        body: decode(MessageBody::new(body))?,
        created_at: Timestamp(created_at),
        edited_at: edited_at.map(Timestamp),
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
}

impl MessageWriter for SqliteStore {
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError> {
        self.connection.execute(
            "INSERT INTO messages (channel_id, author_id, body, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                id_to_sql(draft.channel_id)?,
                id_to_sql(draft.author_id)?,
                draft.body.as_str(),
                draft.created_at.0
            ],
        )?;
        id_from_sql(self.connection.last_insert_rowid())
    }

    fn update_message(
        &mut self,
        id: MessageId,
        body: &MessageBody,
        edited_at: Timestamp,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE messages SET body = ?2, edited_at = ?3 WHERE id = ?1",
            params![id_to_sql(id)?, body.as_str(), edited_at.0],
        )?;
        Ok(())
    }

    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError> {
        self.connection
            .execute("DELETE FROM messages WHERE id = ?1", [id_to_sql(id)?])?;
        Ok(())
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

    /// Même règle que `chat::is_unread`, en SQL : messages des autres,
    /// postérieurs au dernier lu et à l'arrivée de l'utilisateur.
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT m.channel_id, COUNT(*) FROM messages m
             LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = m.channel_id
             WHERE m.author_id != ?1 AND m.id > ?2
               AND m.id > COALESCE(r.last_read_message_id, 0)
             GROUP BY m.channel_id ORDER BY m.channel_id",
        )?;
        let rows = statement.query_map(params![id_to_sql(user)?, floor_to_sql(floor)?], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.map(|row| {
            let (channel, count) = row?;
            Ok(UnreadCount {
                channel_id: id_from_sql(channel)?,
                count: decode(u64::try_from(count))?,
            })
        })
        .collect()
    }
}
