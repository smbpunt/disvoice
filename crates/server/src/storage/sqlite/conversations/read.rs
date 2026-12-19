//! Reading of the conversations for one of their participants: one, a page
//! of their list, their unread at the connection (queries of T117).

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, ConversationCursor, ConversationName, Nickname, Participant,
    Timestamp, UnreadCount, UserId,
};
use rusqlite::{OptionalExtension, Row, params};

use super::super::{SqliteStore, decode, id_from_sql, id_to_sql};
use super::kind_from_sql;
use crate::chat::MessageReader;
use crate::direct::ConversationRow;
use crate::rights::HistoryFloor;
use crate::rights::direct::{self, Listing, Seat};
use crate::storage::StoreError;

/// Columns of a conversation for participant `?1`, its seat, and the last
/// message they read or that is under their floor (`seen`).
const HEAD_COLUMNS: &str = "SELECT c.channel_id, c.kind, c.name, c.manager_id, c.created_at,
            c.last_activity, cm.floor_message_id, cm.hidden,
            MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0))
     FROM conversation_members cm
     JOIN conversations c ON c.channel_id = cm.channel_id
     LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id";

/// Order of the list: by decreasing activity, then decreasing identifier.
const LIST_ORDER: &str = "ORDER BY c.last_activity DESC, c.channel_id DESC LIMIT ?2";

/// Unread of participant `?1` in conversation `?2` above `?3`; among them,
/// those that mention them, and those that reply to one of their messages
/// without mentioning them. `@tous` does not exist there (F316).
const UNREAD_SQL: &str = "SELECT COUNT(*),
        COALESCE(SUM(EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)), 0),
        COALESCE(SUM(NOT EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)
            AND EXISTS (SELECT 1 FROM messages q
            WHERE q.id = m.reply_to AND q.channel_id = m.channel_id AND q.author_id = ?1)), 0)
     FROM messages m WHERE m.channel_id = ?2 AND m.id > ?3 AND m.author_id <> ?1";

/// Unread at the connection (T117): the `?2` most recently active
/// conversations of the list of `?1` that have some.
const CONNECTION_UNREAD_SQL: &str = "WITH mine AS (
        SELECT cm.channel_id, c.last_activity,
               MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0)) AS seen
        FROM conversation_members cm
        JOIN conversations c ON c.channel_id = cm.channel_id
        LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id
        WHERE cm.user_id = ?1 AND cm.hidden = 0),
    unread AS (
        SELECT channel_id, seen FROM mine
        WHERE EXISTS (SELECT 1 FROM messages m WHERE m.channel_id = mine.channel_id
                      AND m.id > mine.seen AND m.author_id <> ?1)
        ORDER BY last_activity DESC, channel_id DESC LIMIT ?2)
    SELECT u.channel_id, COUNT(*),
           SUM(EXISTS (SELECT 1 FROM message_mentions mm
               WHERE mm.message_id = m.id AND mm.user_id = ?1)),
           SUM(NOT EXISTS (SELECT 1 FROM message_mentions mm
               WHERE mm.message_id = m.id AND mm.user_id = ?1)
               AND EXISTS (SELECT 1 FROM messages q
               WHERE q.id = m.reply_to AND q.channel_id = m.channel_id AND q.author_id = ?1))
    FROM unread u
    JOIN messages m ON m.channel_id = u.channel_id AND m.id > u.seen
    WHERE m.author_id <> ?1
    GROUP BY u.channel_id";

/// What a row of `HEAD_COLUMNS` holds.
type HeadRow = (
    i64,
    String,
    Option<String>,
    Option<i64>,
    (i64, i64),
    (i64, bool, i64),
);

fn head_row(row: &Row<'_>) -> rusqlite::Result<HeadRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        (row.get(4)?, row.get(5)?),
        (row.get(6)?, row.get(7)?, row.get(8)?),
    ))
}

fn count(value: i64) -> Result<u64, StoreError> {
    decode(u64::try_from(value))
}

fn floor(value: i64) -> Result<HistoryFloor, StoreError> {
    Ok(HistoryFloor::new(count(value)?))
}

impl SqliteStore {
    /// The conversation of a head row, completed for participant `user`.
    fn complete(&self, user: UserId, head: HeadRow) -> Result<ConversationRow, StoreError> {
        let (channel, kind, name, manager, (created_at, activity_at), (floor_id, hidden, seen)) =
            head;
        let channel: ChannelId = id_from_sql(channel)?;
        let seat = Seat {
            user,
            floor: floor(floor_id)?,
            listing: if hidden {
                Listing::Hidden
            } else {
                Listing::Shown
            },
        };
        let participants = direct::seen_from(seat.floor, self.participants(channel)?);
        Ok(ConversationRow {
            channel,
            kind: kind_from_sql(&kind)?,
            name: decode(name.map(ConversationName::new).transpose())?,
            manager: manager.map(id_from_sql).transpose()?,
            created_at: Timestamp(created_at),
            activity_at: Timestamp(activity_at),
            participants,
            last_message: self.last_message(channel, seat.floor)?,
            unread: self.unread_above(channel, user, floor(seen)?)?,
            seat,
        })
    }

    /// Participants of a conversation, by arrival then identifier, with
    /// their nickname and picture of the moment.
    pub(crate) fn participants(&self, channel: ChannelId) -> Result<Vec<Participant>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT cm.user_id, u.nickname, u.avatar_id, cm.joined_at,
                    cm.published_read_message_id
             FROM conversation_members cm JOIN users u ON u.id = cm.user_id
             WHERE cm.channel_id = ?1 ORDER BY cm.joined_at, cm.user_id",
        )?;
        let rows = statement.query_map([id_to_sql(channel)?], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?;
        rows.map(|row| {
            let (user, nickname, avatar, joined_at, seen) = row?;
            Ok(Participant {
                user_id: id_from_sql(user)?,
                nickname: decode(Nickname::new(nickname))?,
                avatar: decode(avatar.map(AvatarId::new).transpose())?,
                joined_at: Timestamp(joined_at),
                seen: (seen > 0).then(|| id_from_sql(seen)).transpose()?,
            })
        })
        .collect()
    }

    /// Last message of a conversation above `floor`.
    fn last_message(
        &self,
        channel: ChannelId,
        floor: HistoryFloor,
    ) -> Result<Option<ChatMessage>, StoreError> {
        let last: Option<i64> = self
            .connection
            .prepare_cached("SELECT MAX(id) FROM messages WHERE channel_id = ?1 AND id > ?2")?
            .query_row(
                params![id_to_sql(channel)?, decode(i64::try_from(floor.get()))?],
                |row| row.get(0),
            )?;
        match last {
            Some(id) => self.message(id_from_sql::<disvoice_protocol::MessageMarker>(id)?),
            None => Ok(None),
        }
    }

    /// Unread of `user` in a conversation above `seen` (F324).
    fn unread_above(
        &self,
        channel: ChannelId,
        user: UserId,
        seen: HistoryFloor,
    ) -> Result<UnreadCount, StoreError> {
        let (total, mentions, replies): (i64, i64, i64) =
            self.connection.prepare_cached(UNREAD_SQL)?.query_row(
                params![
                    id_to_sql(user)?,
                    id_to_sql(channel)?,
                    decode(i64::try_from(seen.get()))?
                ],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
        Ok(UnreadCount {
            channel_id: channel,
            count: count(total)?,
            mentions: count(mentions)?,
            everyone_mentions: 0,
            replies: count(replies)?,
        })
    }

    /// Does this member exist (connected or not, banned included)?
    pub(crate) fn member_exists(&self, user: UserId) -> Result<bool, StoreError> {
        let found: Option<i64> = self
            .connection
            .query_row(
                "SELECT 1 FROM users WHERE id = ?1",
                [id_to_sql(user)?],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Conversation `id` as `user` sees it; `None` if they do not take part.
    pub(crate) fn conversation(
        &self,
        id: ChannelId,
        user: UserId,
    ) -> Result<Option<ConversationRow>, StoreError> {
        let sql = format!("{HEAD_COLUMNS} WHERE cm.user_id = ?1 AND cm.channel_id = ?2");
        let head = self
            .connection
            .prepare_cached(&sql)?
            .query_row(params![id_to_sql(user)?, id_to_sql(id)?], head_row)
            .optional()?;
        head.map(|head| self.complete(user, head)).transpose()
    }

    /// At most `limit` conversations in the list of `user`, after `before`
    /// (from the most recent if `None`), by decreasing activity then
    /// decreasing identifier (F323).
    pub(crate) fn conversations(
        &self,
        user: UserId,
        before: Option<ConversationCursor>,
        limit: usize,
    ) -> Result<Vec<ConversationRow>, StoreError> {
        let limit = decode(i64::try_from(limit))?;
        let heads: Vec<HeadRow> = match before {
            None => {
                let sql =
                    format!("{HEAD_COLUMNS} WHERE cm.user_id = ?1 AND cm.hidden = 0 {LIST_ORDER}");
                let mut statement = self.connection.prepare_cached(&sql)?;
                let rows = statement.query_map(params![id_to_sql(user)?, limit], head_row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
            Some(cursor) => {
                let sql = format!(
                    "{HEAD_COLUMNS} WHERE cm.user_id = ?1 AND cm.hidden = 0
                     AND (c.last_activity, c.channel_id) < (?3, ?4) {LIST_ORDER}"
                );
                let mut statement = self.connection.prepare_cached(&sql)?;
                let after = (cursor.activity_at.0, id_to_sql(cursor.channel_id)?);
                let values = params![id_to_sql(user)?, limit, after.0, after.1];
                let rows = statement.query_map(values, head_row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
        };
        heads
            .into_iter()
            .map(|head| self.complete(user, head))
            .collect()
    }

    /// Unread of the `limit` most recently active conversations in the list
    /// of `user` that have some (F324).
    pub(crate) fn conversation_unread(
        &self,
        user: UserId,
        limit: usize,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut statement = self.connection.prepare_cached(CONNECTION_UNREAD_SQL)?;
        let values = params![id_to_sql(user)?, decode(i64::try_from(limit))?];
        let rows = statement.query_map(values, |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        rows.map(|row| {
            let (channel, total, mentions, replies) = row?;
            Ok(UnreadCount {
                channel_id: id_from_sql(channel)?,
                count: count(total)?,
                mentions: count(mentions)?,
                everyone_mentions: 0,
                replies: count(replies)?,
            })
        })
        .collect()
    }
}
