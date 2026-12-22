//! Pinned messages (F217 to F219).

use disvoice_protocol::{ChannelId, ChatMessage, MessageId};
use rusqlite::params;

use super::chat::{MESSAGE_COLUMNS, floor_to_sql, message_from_row, read_row};
use super::{SqliteStore, decode, id_to_sql, size_from_sql};
use crate::chat::{PinReader, PinWriter};
use crate::rights::HistoryFloor;
use crate::storage::StoreError;

impl PinReader for SqliteStore {
    fn pinned_count(&self, channel: ChannelId) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM pins p JOIN messages m ON m.id = p.message_id
             WHERE m.channel_id = ?1",
            [id_to_sql(channel)?],
            |row| row.get(0),
        )?;
        size_from_sql(count)
    }

    fn pinned_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        // Pins drive the read: there are few per channel.
        let sql = format!(
            "{MESSAGE_COLUMNS} WHERE m.id IN (SELECT message_id FROM pins)
             AND m.channel_id = ?1 AND (?2 IS NULL OR m.id < ?2) AND m.id > ?3
             ORDER BY m.id DESC LIMIT ?4"
        );
        let before = before.map(id_to_sql).transpose()?;
        let floor = floor_to_sql(floor.unwrap_or_default())?;
        let limit = decode(i64::try_from(limit))?;
        let mut statement = self.connection.prepare(&sql)?;
        let channel = id_to_sql(channel)?;
        let rows = statement.query_map(params![channel, before, floor, limit], read_row)?;
        let previews = self.preview_state()?;
        rows.map(|row| message_from_row(row?, previews)).collect()
    }
}

impl PinWriter for SqliteStore {
    fn insert_pin(&mut self, message: MessageId) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO pins (message_id) VALUES (?1)",
            [id_to_sql(message)?],
        )?;
        Ok(())
    }

    fn delete_pin(&mut self, message: MessageId) -> Result<bool, StoreError> {
        let deleted = self.connection.execute(
            "DELETE FROM pins WHERE message_id = ?1",
            [id_to_sql(message)?],
        )?;
        Ok(deleted > 0)
    }
}
