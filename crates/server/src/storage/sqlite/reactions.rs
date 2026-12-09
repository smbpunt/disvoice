//! Réactions des messages (F206 à F210).

use disvoice_protocol::{Emoji, MessageId, Nickname, Reactor};
use rusqlite::params;

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::chat::{Reaction, ReactionReader, ReactionWriter};
use crate::storage::StoreError;

impl ReactionReader for SqliteStore {
    fn reactions_of(&self, message: MessageId) -> Result<Vec<Reaction>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT emoji, user_id FROM reactions WHERE message_id = ?1 ORDER BY id",
        )?;
        let rows = statement.query_map([id_to_sql(message)?], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        rows.map(|row| {
            let (emoji, user) = row?;
            Ok(Reaction {
                emoji: decode(Emoji::new(&emoji))?,
                user_id: id_from_sql(user)?,
            })
        })
        .collect()
    }

    fn reactors(
        &self,
        message: MessageId,
        emoji: Emoji,
        limit: usize,
    ) -> Result<Vec<Reactor>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT r.user_id, u.nickname FROM reactions r JOIN users u ON u.id = r.user_id
             WHERE r.message_id = ?1 AND r.emoji = ?2 ORDER BY r.id LIMIT ?3",
        )?;
        let limit = decode(i64::try_from(limit))?;
        let rows = statement
            .query_map(params![id_to_sql(message)?, emoji.as_str(), limit], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
        rows.map(|row| {
            let (user, nickname) = row?;
            Ok(Reactor {
                user_id: id_from_sql(user)?,
                nickname: decode(Nickname::new(nickname))?,
            })
        })
        .collect()
    }
}

impl ReactionWriter for SqliteStore {
    fn insert_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError> {
        let inserted = self.connection.execute(
            "INSERT OR IGNORE INTO reactions (message_id, emoji, user_id) VALUES (?1, ?2, ?3)",
            params![
                id_to_sql(message)?,
                reaction.emoji.as_str(),
                id_to_sql(reaction.user_id)?
            ],
        )?;
        Ok(inserted > 0)
    }

    fn delete_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError> {
        let deleted = self.connection.execute(
            "DELETE FROM reactions WHERE message_id = ?1 AND emoji = ?2 AND user_id = ?3",
            params![
                id_to_sql(message)?,
                reaction.emoji.as_str(),
                id_to_sql(reaction.user_id)?
            ],
        )?;
        Ok(deleted > 0)
    }

    fn clear_reaction(&mut self, message: MessageId, emoji: Emoji) -> Result<bool, StoreError> {
        let deleted = self.connection.execute(
            "DELETE FROM reactions WHERE message_id = ?1 AND emoji = ?2",
            params![id_to_sql(message)?, emoji.as_str()],
        )?;
        Ok(deleted > 0)
    }
}
