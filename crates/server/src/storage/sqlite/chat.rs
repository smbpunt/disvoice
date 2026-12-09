//! Messages de chat, leurs mentions et les non-lus.

use disvoice_protocol::{
    ChannelId, ChatMessage, MentionSet, MentionedUsers, MessageBody, MessageId, Nickname, PinState,
    Role, Timestamp, UnreadCount, UserId,
};
use rusqlite::{OptionalExtension, Row, params};

use super::layout::{audience_from_sql, history_from_sql};
use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::chat::{
    ChannelLookup, MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter,
    ReadStateStore,
};
use crate::rights::{ChannelPolicy, HistoryFloor, Viewer};
use crate::storage::StoreError;

/// Colonnes d'un message avec le pseudo courant de son auteur et ses
/// mentions (`@tous`, puis les identifiants séparés par des virgules).
const MESSAGE_COLUMNS: &str = "SELECT m.id, m.channel_id, m.author_id, u.nickname, m.body,
     m.created_at, m.edited_at, m.mentions_everyone,
     (SELECT group_concat(mm.user_id) FROM message_mentions mm WHERE mm.message_id = m.id)
     FROM messages m JOIN users u ON u.id = m.author_id";

/// Message lu en base, mentions comprises.
struct MessageRow {
    id: i64,
    channel: i64,
    author: i64,
    nickname: String,
    body: String,
    created_at: i64,
    edited_at: Option<i64>,
    everyone: bool,
    mentioned: Option<String>,
}

fn read_row(row: &Row<'_>) -> rusqlite::Result<MessageRow> {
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
    })
}

/// Mentions telles qu'en base.
fn mentions_from_sql(everyone: bool, mentioned: Option<String>) -> Result<MentionSet, StoreError> {
    if everyone {
        return Ok(MentionSet::Everyone);
    }
    let users = mentioned
        .iter()
        .flat_map(|list| list.split(','))
        .map(|id| id_from_sql(decode(id.parse::<i64>())?))
        .collect::<Result<Vec<UserId>, StoreError>>()?;
    Ok(MentionSet::Users {
        users: decode(MentionedUsers::new(users))?,
    })
}

/// Plancher d'historique en entier SQLite.
fn floor_to_sql(floor: HistoryFloor) -> Result<i64, StoreError> {
    decode(i64::try_from(floor.get()))
}

fn message_from_row(row: MessageRow) -> Result<ChatMessage, StoreError> {
    Ok(ChatMessage {
        id: id_from_sql(row.id)?,
        channel_id: id_from_sql(row.channel)?,
        author_id: id_from_sql(row.author)?,
        author_nickname: decode(Nickname::new(row.nickname))?,
        body: decode(MessageBody::new(row.body))?,
        created_at: Timestamp(row.created_at),
        edited_at: row.edited_at.map(Timestamp),
        mentions: mentions_from_sql(row.everyone, row.mentioned)?,
        // Réponses (T60) et épingles (T62) pas encore livrées.
        reply: None,
        pin: PinState::Unpinned,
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
        // Ses mentions partent avec lui (ON DELETE CASCADE).
        self.connection
            .execute("DELETE FROM messages WHERE id = ?1", [id_to_sql(id)?])?;
        Ok(())
    }

    fn set_mentions(&mut self, id: MessageId, mentions: &MentionSet) -> Result<(), StoreError> {
        let id = id_to_sql(id)?;
        let transaction = self.connection.savepoint()?;
        transaction.execute("DELETE FROM message_mentions WHERE message_id = ?1", [id])?;
        let (everyone, users) = match mentions {
            MentionSet::Everyone => (true, &[][..]),
            MentionSet::Users { users } => (false, users.as_slice()),
        };
        transaction.execute(
            "UPDATE messages SET mentions_everyone = ?2 WHERE id = ?1",
            params![id, everyone],
        )?;
        for user in users {
            transaction.execute(
                "INSERT INTO message_mentions (message_id, user_id) VALUES (?1, ?2)",
                params![id, id_to_sql(*user)?],
            )?;
        }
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

    /// Même règle que `chat::is_unread`, en SQL : messages des autres,
    /// postérieurs au dernier lu et à l'arrivée de l'utilisateur ; parmi
    /// eux, ceux qui le mentionnent par `@pseudo`, et à part ceux qui
    /// mentionnent tout le monde (F152).
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT m.channel_id, COUNT(*),
                    SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
                        WHERE mm.message_id = m.id AND mm.user_id = ?1)),
                    SUM(m.mentions_everyone)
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
            ))
        })?;
        rows.map(|row| {
            let (channel, count, mentions, everyone) = row?;
            Ok(UnreadCount {
                channel_id: id_from_sql(channel)?,
                count: decode(u64::try_from(count))?,
                mentions: decode(u64::try_from(mentions))?,
                everyone_mentions: decode(u64::try_from(everyone))?,
                // Réponses comptées avec T60.
                replies: 0,
            })
        })
        .collect()
    }
}
