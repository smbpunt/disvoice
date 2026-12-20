//! What decides who may write to whom (F332, F336, F339, F340): the
//! standing of a participant in a conversation, a member someone wants to
//! reach, the other member of a direct message as its state shows them, and
//! whether a direct message was ever written to (F322). The decisions are in
//! `rights::direct`; this module only reads.

use disvoice_protocol::{ChannelId, ConversationKind, Role, Timestamp, UserId};
use rusqlite::{OptionalExtension, params};

use super::super::{SqliteStore, id_to_sql};
use super::{banned_sql, blocked_sql, kind_from_sql};
use crate::direct::Pair;
use crate::rights::direct::{Counterpart, Peer, Standing, Target};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;

impl SqliteStore {
    /// Standing of `user` in conversation `id` at `now`; `None` if they do
    /// not take part in it.
    pub(crate) fn conversation_standing(
        &self,
        id: ChannelId,
        user: UserId,
        now: Timestamp,
    ) -> Result<Option<Standing>, StoreError> {
        let head: Option<(String, Option<i64>)> = self
            .connection
            .prepare_cached(
                "SELECT c.kind, o.user_id
                 FROM conversation_members cm
                 JOIN conversations c ON c.channel_id = cm.channel_id
                 LEFT JOIN conversation_members o ON c.kind = 'direct'
                      AND o.channel_id = c.channel_id AND o.user_id <> cm.user_id
                 WHERE cm.channel_id = ?1 AND cm.user_id = ?2",
            )?
            .query_row(params![id_to_sql(id)?, id_to_sql(user)?], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        let Some((kind, peer)) = head else {
            return Ok(None);
        };
        let peer = match peer {
            Some(peer) => Some(self.peer(user, super::super::id_from_sql(peer)?, now)?),
            None => None,
        };
        Ok(Some(Standing {
            kind: kind_from_sql(&kind)?,
            features: self.server_settings()?.direct,
            peer,
        }))
    }

    /// The other member `other` of a direct message, as its state shows
    /// them at `now` (F332, F339).
    pub(crate) fn counterpart(
        &self,
        other: UserId,
        now: Timestamp,
    ) -> Result<Counterpart, StoreError> {
        let sql = format!(
            "SELECT {}, direct_policy = 'nobody' FROM users WHERE id = ?1",
            banned_sql("?1", "?2"),
        );
        let found = self
            .connection
            .prepare_cached(&sql)?
            .query_row(params![id_to_sql(other)?, now.0], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        let (banned, refuses) = found.unwrap_or((false, false));
        Ok(Counterpart { banned, refuses })
    }

    /// Role of member `user` now, as their admin key says.
    pub(crate) fn role_of_member(&self, user: UserId) -> Result<Role, StoreError> {
        let admin: bool = self
            .connection
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM admin_keys a JOIN users u
                     ON u.public_key = a.public_key WHERE u.id = ?1)",
            )?
            .query_row([id_to_sql(user)?], |row| row.get(0))?;
        Ok(super::super::role_from_sql(admin))
    }

    /// The other member of a direct message of `user`, at `now`.
    fn peer(&self, user: UserId, other: UserId, now: Timestamp) -> Result<Peer, StoreError> {
        let target = self.target(user, other, now)?;
        Ok(Peer {
            banned: target.banned,
            blocked: target.blocks_requester || self.has_blocked(user, other)?,
            refuses: target.refuses,
        })
    }

    /// `target` as `requester` reaches them at `now`.
    pub(crate) fn target(
        &self,
        requester: UserId,
        target: UserId,
        now: Timestamp,
    ) -> Result<Target, StoreError> {
        let sql = format!(
            "SELECT {}, direct_policy = 'nobody', {} FROM users WHERE id = ?1",
            banned_sql("?1", "?2"),
            blocked_sql("?1", "?3"),
        );
        let found = self
            .connection
            .prepare_cached(&sql)?
            .query_row(
                params![id_to_sql(target)?, now.0, id_to_sql(requester)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let (banned, refuses, blocks_requester) = found.unwrap_or((false, false, false));
        Ok(Target {
            banned,
            blocks_requester,
            refuses,
        })
    }

    /// Did `user` block `other`?
    pub(crate) fn has_blocked(&self, user: UserId, other: UserId) -> Result<bool, StoreError> {
        let sql = format!("SELECT {}", blocked_sql("?1", "?2"));
        Ok(self
            .connection
            .prepare_cached(&sql)?
            .query_row(params![id_to_sql(user)?, id_to_sql(other)?], |row| {
                row.get(0)
            })?)
    }

    /// Is `user` banned at `now`?
    pub(crate) fn is_banned(&self, user: UserId, now: Timestamp) -> Result<bool, StoreError> {
        let sql = format!("SELECT {}", banned_sql("?1", "?2"));
        Ok(self
            .connection
            .prepare_cached(&sql)?
            .query_row(params![id_to_sql(user)?, now.0], |row| row.get(0))?)
    }

    /// The direct message of `pair` and whether it was ever written to;
    /// `None` if there is none.
    pub(crate) fn direct_of(&self, pair: Pair) -> Result<Option<(ChannelId, bool)>, StoreError> {
        let found: Option<(i64, bool)> = self
            .connection
            .prepare_cached(
                "SELECT channel_id, written FROM conversations
                 WHERE low_user_id = ?1 AND high_user_id = ?2",
            )?
            .query_row(
                params![id_to_sql(pair.low)?, id_to_sql(pair.high)?],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        found
            .map(|(channel, written)| Ok((super::super::id_from_sql(channel)?, written)))
            .transpose()
    }

    /// The direct messages and groups of `user`, with the other member of
    /// each direct message (`None` for a group).
    pub(crate) fn conversations_of(
        &self,
        user: UserId,
    ) -> Result<Vec<(ChannelId, ConversationKind, Option<UserId>)>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT c.channel_id, c.kind, o.user_id
             FROM conversation_members cm
             JOIN conversations c ON c.channel_id = cm.channel_id
             LEFT JOIN conversation_members o ON c.kind = 'direct'
                  AND o.channel_id = c.channel_id AND o.user_id <> cm.user_id
             WHERE cm.user_id = ?1 ORDER BY c.channel_id",
        )?;
        let rows = statement.query_map([id_to_sql(user)?], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (channel, kind, other) = row?;
            Ok((
                super::super::id_from_sql(channel)?,
                kind_from_sql(&kind)?,
                other.map(super::super::id_from_sql).transpose()?,
            ))
        })
        .collect()
    }
}
