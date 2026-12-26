//! Where each member stopped reading a channel, and the unread counts of
//! the channels of the layout.

use disvoice_protocol::{ChannelId, MessageId, UnreadCount, UserId};
use rusqlite::{OptionalExtension, params};

use super::floor_to_sql;
use crate::chat::ReadStateStore;
use crate::rights::HistoryFloor;
use crate::storage::StoreError;
use crate::storage::sqlite::{SqliteStore, decode, id_from_sql, id_to_sql};

impl ReadStateStore for SqliteStore {
    fn last_read(&self, user: UserId, channel: ChannelId) -> Result<Option<MessageId>, StoreError> {
        let last: Option<i64> = self
            .connection
            .prepare_cached(
                "SELECT last_read_message_id FROM read_states
                 WHERE user_id = ?1 AND channel_id = ?2",
            )?
            .query_row([id_to_sql(user)?, id_to_sql(channel)?], |row| row.get(0))
            .optional()?;
        last.map(id_from_sql).transpose()
    }

    fn set_last_read(
        &mut self,
        user: UserId,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<(), StoreError> {
        self.connection
            .prepare_cached(
                "INSERT INTO read_states (user_id, channel_id, last_read_message_id)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT (user_id, channel_id)
                 DO UPDATE SET last_read_message_id = excluded.last_read_message_id",
            )?
            .execute(params![
                id_to_sql(user)?,
                id_to_sql(channel)?,
                id_to_sql(message)?
            ])?;
        Ok(())
    }

    /// Same rule as `chat::is_unread`, in SQL: messages of others,
    /// after the last read and the arrival of the user; among
    /// them, those that mention them by `@nickname`, apart from those that
    /// mention everyone (F152), and apart again from those that
    /// reply to an existing message of the user without mentioning them
    /// (F215), like `chat::notice`. Led by the channels of the layout
    /// (index `channels_in_layout`): the messages of the conversations are
    /// never read (T117). The note of a playback never counts (F540).
    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT m.channel_id, COUNT(*),
                    SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
                        WHERE mm.message_id = m.id AND mm.user_id = ?1)),
                    SUM(m.mentions_everyone),
                    SUM(NOT m.mentions_everyone AND NOT EXISTS (SELECT 1 FROM message_mentions mm
                        WHERE mm.message_id = m.id AND mm.user_id = ?1)
                        AND EXISTS (SELECT 1 FROM messages q
                        WHERE q.id = m.reply_to AND q.channel_id = m.channel_id
                        AND q.author_id = ?1))
             FROM channels c
             LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = c.id
             JOIN messages m ON m.channel_id = c.id
                            AND m.id > MAX(?2, COALESCE(r.last_read_message_id, 0))
             WHERE c.place = 'layout' AND m.author_id != ?1
               AND NOT EXISTS (SELECT 1 FROM playback_notes n WHERE n.message_id = m.id)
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
