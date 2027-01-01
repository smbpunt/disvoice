//! Where a member can be read (F602): their last message in each place, by the
//! index of the authors, and those who share a conversation with them.

use disvoice_protocol::{ChannelId, MessageId, UserId};
use rusqlite::params;

use super::places::{SEAT_COLUMNS, seat_from_row, seat_row};
use super::{SqliteStore, id_from_sql, id_to_sql};
use crate::members::TraceReader;
use crate::rights::Traces;
use crate::rights::direct::{Listing, Seat};
use crate::storage::StoreError;

/// Last message of an author in each place.
const LAST_MESSAGES: &str = "SELECT channel_id, MAX(id) AS id FROM messages
     WHERE author_id = ?1 GROUP BY channel_id";

impl SqliteStore {
    /// Seats of the others in the conversations of `user`, but a direct message
    /// that never appeared to them (F322).
    fn seats_beside(&self, user: UserId) -> Result<Vec<Seat>, StoreError> {
        let sql = format!(
            "{SEAT_COLUMNS}
             WHERE cm.channel_id IN
                   (SELECT channel_id FROM conversation_members WHERE user_id = ?1)
               AND cm.user_id <> ?1 AND (c.written OR NOT cm.hidden)"
        );
        self.seats_by(&sql, user)
    }

    /// Seats from which a message of `user`, who may have left since, is
    /// readable (F320).
    fn seats_reading(&self, user: UserId) -> Result<Vec<Seat>, StoreError> {
        let sql = format!(
            "{SEAT_COLUMNS}
             JOIN ({LAST_MESSAGES}) last ON last.channel_id = cm.channel_id
             WHERE cm.user_id <> ?1 AND cm.floor_message_id < last.id"
        );
        self.seats_by(&sql, user)
    }

    fn seats_by(&self, sql: &str, user: UserId) -> Result<Vec<Seat>, StoreError> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let rows = statement.query_map([id_to_sql(user)?], seat_row)?;
        rows.map(|row| seat_from_row(row?)).collect()
    }

    fn last_messages(&self, user: UserId) -> Result<Vec<(ChannelId, MessageId)>, StoreError> {
        let mut statement = self.connection.prepare_cached(LAST_MESSAGES)?;
        let rows = statement.query_map(params![id_to_sql(user)?], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.map(|row| {
            let (channel, last) = row?;
            Ok((id_from_sql(channel)?, id_from_sql(last)?))
        })
        .collect()
    }
}

impl TraceReader for SqliteStore {
    fn traces_of(&self, user: UserId) -> Result<Traces, StoreError> {
        let mut seats = self.seats_beside(user)?;
        seats.extend(self.seats_reading(user)?);
        // A group without any message does not exist yet for those invited.
        seats.retain(|seat| seat.listing != Listing::Pending);
        Ok(Traces {
            messages: self.last_messages(user)?,
            correspondents: seats.iter().map(|seat| seat.user).collect(),
        })
    }
}
