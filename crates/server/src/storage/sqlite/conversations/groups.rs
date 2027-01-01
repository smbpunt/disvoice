//! Groups (F318 to F320): created, joined, left, renamed, managed, and
//! deleted with everything they hold when the last participant leaves. The
//! rules are decided by `direct` and `rights::direct`; this module only
//! reads and writes.

use disvoice_protocol::{ChannelId, ConversationName, Timestamp, UserId};
use rusqlite::{OptionalExtension, params};

use super::super::{SqliteStore, decode, id_from_sql, id_to_sql, size_from_sql};
use super::{Founding, insert_conversation, kind_from_sql};
use crate::direct::{Candidate, Head};
use crate::rights::direct::{self, Listing, Shelf, may_converse};
use crate::roles::RolesReader;
use crate::storage::StoreError;

impl SqliteStore {
    /// Kind, name, manager of conversation `id`, and whether it was ever
    /// written to; `None` if it is not a conversation.
    pub(crate) fn head(&self, id: ChannelId) -> Result<Option<Head>, StoreError> {
        let row: Option<(String, Option<String>, Option<i64>, bool)> = self
            .connection
            .query_row(
                "SELECT kind, name, manager_id, written FROM conversations WHERE channel_id = ?1",
                [id_to_sql(id)?],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        row.map(|(kind, name, manager, written)| {
            Ok(Head {
                kind: kind_from_sql(&kind)?,
                name: decode(name.map(ConversationName::new).transpose())?,
                manager: manager.map(id_from_sql).transpose()?,
                written,
            })
        })
        .transpose()
    }

    /// Number of participants of conversation `id`, banned ones included.
    pub(crate) fn participant_count(&self, id: ChannelId) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM conversation_members WHERE channel_id = ?1",
            [id_to_sql(id)?],
            |row| row.get(0),
        )?;
        size_from_sql(count)
    }

    /// Number of groups `user` takes part in (F318).
    pub(crate) fn group_count(&self, user: UserId) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM conversation_members cm
             JOIN conversations c ON c.channel_id = cm.channel_id
             WHERE cm.user_id = ?1 AND c.kind = 'group'",
            [id_to_sql(user)?],
            |row| row.get(0),
        )?;
        size_from_sql(count)
    }

    /// Creates a group of `creator`, its manager, and `invitees` at `now`,
    /// in the transaction of the caller (F318). Only the creator shows it:
    /// it appears to the invitees at its first message (F322).
    pub(crate) fn insert_group(
        &mut self,
        creator: UserId,
        invitees: &[UserId],
        name: Option<&ConversationName>,
        now: Timestamp,
    ) -> Result<ChannelId, StoreError> {
        let founding = Founding::Group {
            manager: creator,
            name,
        };
        let channel = insert_conversation(&self.connection, &founding, now)?;
        let channel = id_from_sql(channel)?;
        self.add_member(channel, creator, now)?;
        for invitee in invitees {
            self.add_member(channel, *invitee, now)?;
        }
        Ok(channel)
    }

    /// Adds `user` to group `id` at `now`: they read nothing at or under the
    /// last message that exists (F320). The group shows in their list at
    /// once if a message was ever written there or if they create it;
    /// otherwise it appears at its first message, like a hidden
    /// conversation (F322). The arrival is the activity of the group, so
    /// that its activity does not date a message they cannot read.
    pub(crate) fn add_member(
        &mut self,
        id: ChannelId,
        user: UserId,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        let head = self
            .head(id)?
            .ok_or_else(|| StoreError::Corrupt(format!("conversation {id} without its row")))?;
        let shelf = Shelf {
            kind: head.kind,
            written: head.written,
            manager: head.manager,
        };
        // Pending: hidden until the first message makes it appear.
        let hidden = direct::listing(user, false, shelf) == Listing::Pending;
        let channel = id_to_sql(id)?;
        self.connection.execute(
            "INSERT INTO conversation_members (user_id, channel_id, joined_at, floor_message_id,
                                               hidden)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(id), 0) FROM messages), ?4)",
            params![id_to_sql(user)?, channel, now.0, hidden],
        )?;
        self.connection.execute(
            "UPDATE conversations SET last_activity = MAX(last_activity, ?2)
             WHERE channel_id = ?1",
            params![channel, now.0],
        )?;
        Ok(())
    }

    /// Takes `user` out of group `id`, with their reading there: rejoining,
    /// they start again from their new arrival (F320).
    pub(crate) fn remove_member(&mut self, id: ChannelId, user: UserId) -> Result<(), StoreError> {
        let values = params![id_to_sql(user)?, id_to_sql(id)?];
        self.connection.execute(
            "DELETE FROM conversation_members WHERE user_id = ?1 AND channel_id = ?2",
            values,
        )?;
        self.connection.execute(
            "DELETE FROM read_states WHERE user_id = ?1 AND channel_id = ?2",
            values,
        )?;
        Ok(())
    }

    /// `user` manages group `id` (F319).
    pub(crate) fn set_manager(&mut self, id: ChannelId, user: UserId) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE conversations SET manager_id = ?2 WHERE channel_id = ?1",
            params![id_to_sql(id)?, id_to_sql(user)?],
        )?;
        Ok(())
    }

    /// Names group `id`, or removes its name (F318).
    pub(crate) fn rename_group(
        &mut self,
        id: ChannelId,
        name: Option<&ConversationName>,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE conversations SET name = ?2 WHERE channel_id = ?1",
            params![id_to_sql(id)?, name.map(|name| name.as_str())],
        )?;
        Ok(())
    }

    /// Participants of group `id` who could manage it, banned or not at
    /// `now`, and by the roles of this instant (F319, F603).
    pub(crate) fn candidates(
        &self,
        id: ChannelId,
        now: Timestamp,
    ) -> Result<Vec<Candidate>, StoreError> {
        let sql = format!(
            "SELECT cm.user_id, cm.joined_at, {}
             FROM conversation_members cm WHERE cm.channel_id = ?1",
            super::banned_sql("cm.user_id", "?2"),
        );
        let roles = self.roles_now()?;
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params![id_to_sql(id)?, now.0], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (user, joined_at, banned) = row?;
            let user = id_from_sql(user)?;
            let powers = roles.powers_of(user);
            Ok(Candidate {
                user,
                joined_at: Timestamp(joined_at),
                banned,
                converses: powers.is_some_and(|powers| may_converse(powers).is_ok()),
            })
        })
        .collect()
    }

    /// Deletes conversation `id` with its messages, their reactions, pins,
    /// mentions and files, its unread and its pending uploads (`ON DELETE
    /// CASCADE`, F319): its identifier may be taken again by any place. A
    /// channel of the layout is never touched here.
    pub(crate) fn delete_conversation(&mut self, id: ChannelId) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM channels WHERE id = ?1 AND place <> 'layout'",
            [id_to_sql(id)?],
        )?;
        Ok(())
    }
}
