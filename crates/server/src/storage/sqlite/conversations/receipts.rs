//! Readings published in the conversations (F328): the last read message
//! of a participant, kept apart from their unread so that an invisible
//! member reads without publishing.

use disvoice_protocol::{ChannelId, MessageId, UserId};
use rusqlite::params;

use super::super::{SqliteStore, id_from_sql, id_to_sql};
use crate::storage::StoreError;

impl SqliteStore {
    /// Publishes the readings of `user` that moved past what was last
    /// published: in conversation `only`, or in all of theirs (`None`),
    /// groups only if `groups` (F340: a reading in a conversation switched
    /// off waits for its return). Returns each conversation where a reading
    /// was published, with the message read.
    pub(crate) fn publish_reads(
        &mut self,
        user: UserId,
        only: Option<ChannelId>,
        groups: bool,
    ) -> Result<Vec<(ChannelId, MessageId)>, StoreError> {
        let only = only.map(id_to_sql).transpose()?;
        let mut statement = self.connection.prepare_cached(
            "UPDATE conversation_members AS cm
             SET published_read_message_id = r.last_read_message_id
             FROM read_states r, conversations c
             WHERE r.user_id = cm.user_id AND r.channel_id = cm.channel_id
               AND c.channel_id = cm.channel_id AND (?3 OR c.kind = 'direct')
               AND cm.user_id = ?1 AND (?2 IS NULL OR cm.channel_id = ?2)
               AND r.last_read_message_id > cm.published_read_message_id
             RETURNING channel_id, published_read_message_id",
        )?;
        let rows = statement.query_map(params![id_to_sql(user)?, only, groups], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut published = rows
            .map(|row| {
                let (channel, message) = row?;
                Ok((id_from_sql(channel)?, id_from_sql(message)?))
            })
            .collect::<Result<Vec<(ChannelId, MessageId)>, StoreError>>()?;
        published.sort();
        Ok(published)
    }
}
