//! Conversations (F315 to F325, migration 0017): opened, hidden, read for one
//! of their participants, listed by activity, and their unread at the
//! connection, with the queries measured by T117.

mod read;

use disvoice_protocol::{ChannelId, ConversationKind, Timestamp, UserId};
use rusqlite::{Connection, OptionalExtension, params};

use super::{SqliteStore, id_from_sql, id_to_sql};
use crate::direct::Pair;
use crate::storage::StoreError;

/// Kind of a conversation as written in `conversations.kind`, and as its
/// place in `channels.place`.
fn kind_to_sql(kind: ConversationKind) -> &'static str {
    match kind {
        ConversationKind::Direct => "direct",
        ConversationKind::Group => "group",
    }
}

/// Kind read from the database.
fn kind_from_sql(text: &str) -> Result<ConversationKind, StoreError> {
    match text {
        "direct" => Ok(ConversationKind::Direct),
        "group" => Ok(ConversationKind::Group),
        other => Err(StoreError::Corrupt(format!(
            "unknown conversation kind {other}"
        ))),
    }
}

/// Creates a conversation of `kind` at `now`: its row in `channels`, whose
/// place is its kind, then its row in `conversations`, in the transaction of
/// the caller. The only writer of `channels.place` other than the layout
/// (whose place is the default one).
fn insert_conversation(
    connection: &Connection,
    kind: ConversationKind,
    now: Timestamp,
    pair: Option<Pair>,
) -> Result<i64, StoreError> {
    let place = kind_to_sql(kind);
    connection.execute(
        "INSERT INTO channels (category_id, name, kind, position, place)
         VALUES (NULL, '', 'text', 0, ?1)",
        [place],
    )?;
    let channel = connection.last_insert_rowid();
    let (low, high) = match pair {
        Some(pair) => (Some(id_to_sql(pair.low)?), Some(id_to_sql(pair.high)?)),
        None => (None, None),
    };
    connection.execute(
        "INSERT INTO conversations
             (channel_id, kind, created_at, last_activity, low_user_id, high_user_id)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![channel, place, now.0, low, high],
    )?;
    Ok(channel)
}

impl SqliteStore {
    /// Direct message of `pair`, asked by `requester`, one of the two: the
    /// existing one, shown again in the list of `requester`, or a new one
    /// created at `now`, in the list of `requester` only (F322). Returns its
    /// place.
    pub(crate) fn open_direct(
        &mut self,
        pair: Pair,
        requester: UserId,
        now: Timestamp,
    ) -> Result<ChannelId, StoreError> {
        let transaction = self.connection.savepoint()?;
        let existing: Option<i64> = transaction
            .query_row(
                "SELECT channel_id FROM conversations WHERE low_user_id = ?1 AND high_user_id = ?2",
                params![id_to_sql(pair.low)?, id_to_sql(pair.high)?],
                |row| row.get(0),
            )
            .optional()?;
        let channel = match existing {
            Some(channel) => {
                transaction.execute(
                    "UPDATE conversation_members SET hidden = 0
                     WHERE channel_id = ?1 AND user_id = ?2",
                    params![channel, id_to_sql(requester)?],
                )?;
                channel
            }
            None => {
                let channel =
                    insert_conversation(&transaction, ConversationKind::Direct, now, Some(pair))?;
                // The other member sees it only at its first message (F322).
                for member in [pair.low, pair.high] {
                    transaction.execute(
                        "INSERT INTO conversation_members (user_id, channel_id, joined_at, hidden)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![id_to_sql(member)?, channel, now.0, member != requester],
                    )?;
                }
                channel
            }
        };
        transaction.commit()?;
        id_from_sql(channel)
    }

    /// Hides conversation `id` from the list of `user` (F325).
    pub(crate) fn hide(&mut self, id: ChannelId, user: UserId) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE conversation_members SET hidden = 1 WHERE channel_id = ?1 AND user_id = ?2",
            params![id_to_sql(id)?, id_to_sql(user)?],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
