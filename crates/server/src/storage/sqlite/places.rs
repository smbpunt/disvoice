//! Places of chat: a channel of the layout or a conversation (column
//! `channels.place`, migration 0017), the seats of the participants of a
//! conversation and its activity.

use disvoice_protocol::{ChannelId, ConversationKind, Timestamp, UserId};
use rusqlite::{OptionalExtension, Row, params};

use super::layout::{audience_from_sql, history_from_sql};
use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::chat::{ChannelLookup, ChatPlace, ConversationActivity};
use crate::rights::direct::{Listing, Seat, Standing};
use crate::rights::{ChannelPolicy, HistoryFloor, Place};
use crate::storage::StoreError;

/// Columns of a seat, in the order read by `seat_from_row`.
const SEAT_COLUMNS: &str = "SELECT user_id, floor_message_id, hidden FROM conversation_members";

fn seat_row(row: &Row<'_>) -> rusqlite::Result<(i64, i64, bool)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

fn seat_from_row((user, floor, hidden): (i64, i64, bool)) -> Result<Seat, StoreError> {
    Ok(Seat {
        user: id_from_sql(user)?,
        floor: HistoryFloor::new(decode(u64::try_from(floor))?),
        listing: if hidden {
            Listing::Hidden
        } else {
            Listing::Shown
        },
    })
}

impl ChannelLookup for SqliteStore {
    fn chat_place(&self, id: ChannelId) -> Result<Option<ChatPlace>, StoreError> {
        // Read at every event of the chat: the statement is kept prepared.
        let found: Option<(String, String, String)> = self
            .connection
            .prepare_cached("SELECT audience, history, place FROM channels WHERE id = ?1")?
            .query_row([id_to_sql(id)?], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .optional()?;
        found
            .map(|(audience, history, place)| match place.as_str() {
                "layout" => Ok(ChatPlace::Channel(ChannelPolicy {
                    audience: audience_from_sql(&audience)?,
                    history: history_from_sql(&history)?,
                    place: Place::Layout,
                })),
                "direct" => Ok(ChatPlace::Conversation(ConversationKind::Direct)),
                "group" => Ok(ChatPlace::Conversation(ConversationKind::Group)),
                other => Err(StoreError::Corrupt(format!("unknown place {other}"))),
            })
            .transpose()
    }

    fn seat(&self, id: ChannelId, user: UserId) -> Result<Option<Seat>, StoreError> {
        let sql = format!("{SEAT_COLUMNS} WHERE channel_id = ?1 AND user_id = ?2");
        let row = self
            .connection
            .prepare_cached(&sql)?
            .query_row(params![id_to_sql(id)?, id_to_sql(user)?], seat_row)
            .optional()?;
        row.map(seat_from_row).transpose()
    }

    fn seats(&self, id: ChannelId) -> Result<Vec<Seat>, StoreError> {
        let sql = format!("{SEAT_COLUMNS} WHERE channel_id = ?1 ORDER BY joined_at, user_id");
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map([id_to_sql(id)?], seat_row)?;
        rows.map(|row| seat_from_row(row?)).collect()
    }

    fn standing(
        &self,
        id: ChannelId,
        user: UserId,
        now: Timestamp,
    ) -> Result<Option<Standing>, StoreError> {
        self.conversation_standing(id, user, now)
    }
}

impl ConversationActivity for SqliteStore {
    /// A hidden conversation comes back for each participant but one who
    /// blocked the author (rule « silenced author » of
    /// `rights::direct::Blocks`, F337).
    fn record_message(
        &mut self,
        id: ChannelId,
        (at, author): (Timestamp, UserId),
    ) -> Result<Vec<UserId>, StoreError> {
        let channel = id_to_sql(id)?;
        self.connection.execute(
            "UPDATE conversations SET last_activity = MAX(last_activity, ?2), written = 1
             WHERE channel_id = ?1",
            params![channel, at.0],
        )?;
        let sql = format!(
            "UPDATE conversation_members SET hidden = 0
             WHERE channel_id = ?1 AND hidden = 1 AND NOT {}
             RETURNING user_id",
            super::conversations::blocked_sql("conversation_members.user_id", "?2"),
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params![channel, id_to_sql(author)?], |row| {
            row.get::<_, i64>(0)
        })?;
        let mut revealed = rows
            .map(|row| id_from_sql(row?))
            .collect::<Result<Vec<UserId>, StoreError>>()?;
        revealed.sort();
        Ok(revealed)
    }
}
