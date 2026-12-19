//! Members with whom a member exchanged the most in their direct message
//! between two, for `direct_peers` of `welcome` (F373): the groups do not
//! count.

use disvoice_protocol::UserId;
use rusqlite::params;

use super::super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::storage::StoreError;

impl SqliteStore {
    /// The `limit` other members of the direct messages of `user` that have
    /// messages, with their number of messages, most first, then by
    /// identifier.
    pub(crate) fn direct_peers(
        &self,
        user: UserId,
        limit: usize,
    ) -> Result<Vec<(UserId, u64)>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT CASE WHEN c.low_user_id = cm.user_id THEN c.high_user_id
                         ELSE c.low_user_id END AS other,
                    COUNT(m.id) AS sent
             FROM conversation_members cm
             JOIN conversations c ON c.channel_id = cm.channel_id AND c.kind = 'direct'
             JOIN messages m ON m.channel_id = cm.channel_id
             WHERE cm.user_id = ?1
             GROUP BY cm.channel_id
             ORDER BY sent DESC, other
             LIMIT ?2",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = statement.query_map(params![id_to_sql(user)?, limit], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.map(|row| {
            let (other, sent) = row?;
            Ok((id_from_sql(other)?, decode(u64::try_from(sent))?))
        })
        .collect()
    }
}
