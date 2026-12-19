//! Blocks and the refusal of the direct messages (F335, F339), and the
//! members a search may find (F321). Kept by identity, never by nickname.

use disvoice_protocol::{
    AvatarId, BlockedUser, ChannelId, DirectPolicy, MAX_BLOCKED, Nickname, Timestamp, UserId,
};
use rusqlite::{OptionalExtension, params};

use super::super::{SqliteStore, decode, id_from_sql, id_to_sql, size_from_sql};
use crate::direct::MemberRow;
use crate::rights::direct::Blocks;
use crate::storage::StoreError;

/// Policy as written in `users.direct_policy`.
fn policy_to_sql(policy: DirectPolicy) -> &'static str {
    match policy {
        DirectPolicy::Everyone => "everyone",
        DirectPolicy::Nobody => "nobody",
    }
}

fn policy_from_sql(text: &str) -> Result<DirectPolicy, StoreError> {
    match text {
        "everyone" => Ok(DirectPolicy::Everyone),
        "nobody" => Ok(DirectPolicy::Nobody),
        other => Err(StoreError::Corrupt(format!(
            "unknown direct policy {other}"
        ))),
    }
}

impl SqliteStore {
    /// `user` blocks `target` at `now`; nothing if already blocked.
    pub(crate) fn block(
        &mut self,
        user: UserId,
        target: UserId,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO blocks (user_id, blocked_id, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (user_id, blocked_id) DO NOTHING",
            params![id_to_sql(user)?, id_to_sql(target)?, now.0],
        )?;
        Ok(())
    }

    /// `user` unblocks `target`; nothing if not blocked.
    pub(crate) fn unblock(&mut self, user: UserId, target: UserId) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM blocks WHERE user_id = ?1 AND blocked_id = ?2",
            params![id_to_sql(user)?, id_to_sql(target)?],
        )?;
        Ok(())
    }

    /// Number of members `user` blocked.
    pub(crate) fn block_count(&self, user: UserId) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM blocks WHERE user_id = ?1",
            [id_to_sql(user)?],
            |row| row.get(0),
        )?;
        size_from_sql(count)
    }

    /// Members blocked by `user`, by increasing identifier, 100 at most.
    pub(crate) fn blocked_ids(&self, user: UserId) -> Result<Vec<UserId>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT blocked_id FROM blocks WHERE user_id = ?1 ORDER BY blocked_id LIMIT ?2",
        )?;
        let limit = decode(i64::try_from(MAX_BLOCKED))?;
        let rows =
            statement.query_map(params![id_to_sql(user)?, limit], |row| row.get::<_, i64>(0))?;
        rows.map(|row| id_from_sql(row?)).collect()
    }

    /// Members blocked by `user`, with their nickname and picture of the
    /// moment, by nickname, 100 at most.
    pub(crate) fn blocked_users(&self, user: UserId) -> Result<Vec<BlockedUser>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id, u.nickname, u.avatar_id FROM blocks b JOIN users u ON u.id = b.blocked_id
             WHERE b.user_id = ?1 ORDER BY u.nickname_key, u.id LIMIT ?2",
        )?;
        let limit = decode(i64::try_from(MAX_BLOCKED))?;
        let rows = statement.query_map(params![id_to_sql(user)?, limit], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, nickname, avatar) = row?;
            Ok(BlockedUser {
                user_id: id_from_sql(id)?,
                nickname: decode(Nickname::new(nickname))?,
                avatar: decode(avatar.map(AvatarId::new).transpose())?,
            })
        })
        .collect()
    }

    /// Blocks between the participants of conversation `id`.
    pub(crate) fn blocks_among(&self, id: ChannelId) -> Result<Blocks, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT b.user_id, b.blocked_id FROM blocks b
             JOIN conversation_members m1 ON m1.user_id = b.user_id AND m1.channel_id = ?1
             JOIN conversation_members m2 ON m2.user_id = b.blocked_id AND m2.channel_id = ?1",
        )?;
        let rows = statement.query_map([id_to_sql(id)?], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        let pairs = rows
            .map(|row| {
                let (blocker, blocked) = row?;
                Ok((id_from_sql(blocker)?, id_from_sql(blocked)?))
            })
            .collect::<Result<Vec<(UserId, UserId)>, StoreError>>()?;
        Ok(Blocks::new(pairs))
    }

    /// Does `user` accept new direct messages (F339)?
    pub(crate) fn direct_policy(&self, user: UserId) -> Result<DirectPolicy, StoreError> {
        let text: Option<String> = self
            .connection
            .query_row(
                "SELECT direct_policy FROM users WHERE id = ?1",
                [id_to_sql(user)?],
                |row| row.get(0),
            )
            .optional()?;
        text.map_or(Ok(DirectPolicy::Everyone), |text| policy_from_sql(&text))
    }

    /// Sets the policy of `user`; `false` if it was already this one.
    pub(crate) fn set_direct_policy(
        &mut self,
        user: UserId,
        policy: DirectPolicy,
    ) -> Result<bool, StoreError> {
        let changed = self.connection.execute(
            "UPDATE users SET direct_policy = ?2 WHERE id = ?1 AND direct_policy <> ?2",
            params![id_to_sql(user)?, policy_to_sql(policy)],
        )?;
        Ok(changed > 0)
    }

    /// Every known member, by nickname, as `requester` could find them at
    /// `now` (F321): banned or not, refusing direct messages or not, and
    /// whether their direct message with `requester` was ever written to.
    pub(crate) fn members_for(
        &self,
        requester: UserId,
        now: Timestamp,
    ) -> Result<Vec<MemberRow>, StoreError> {
        let sql = format!(
            "SELECT u.id, u.nickname, u.avatar_id, {}, u.direct_policy = 'nobody',
                    EXISTS (SELECT 1 FROM conversations c WHERE c.written = 1
                            AND ((c.low_user_id = u.id AND c.high_user_id = ?1)
                              OR (c.low_user_id = ?1 AND c.high_user_id = u.id)))
             FROM users u ORDER BY u.nickname_key, u.id",
            super::banned_sql("u.id", "?2"),
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement.query_map(params![id_to_sql(requester)?, now.0], |row| {
            Ok((
                (row.get::<_, i64>(0)?, row.get::<_, String>(1)?),
                row.get::<_, Option<String>>(2)?,
                (row.get(3)?, row.get(4)?, row.get(5)?),
            ))
        })?;
        rows.map(|row| {
            let ((id, nickname), avatar, (banned, refuses, written)) = row?;
            Ok(MemberRow {
                user_id: id_from_sql(id)?,
                nickname: decode(Nickname::new(nickname))?,
                avatar: decode(avatar.map(AvatarId::new).transpose())?,
                banned,
                refuses,
                written,
            })
        })
        .collect()
    }
}
