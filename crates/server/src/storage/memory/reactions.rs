//! Reactions and pins in memory.

use disvoice_protocol::{ChannelId, ChatMessage, Emoji, MessageId, Reactor};

use super::MemoryStore;
use crate::chat::{MessageReader, PinReader, PinWriter, Reaction, ReactionReader, ReactionWriter};
use crate::rights::HistoryFloor;
use crate::storage::StoreError;

impl MemoryStore {
    /// Removes the reactions and pins of deleted messages, like
    /// `ON DELETE CASCADE` in SQLite.
    pub(super) fn forget_orphans(&mut self) {
        let messages = &self.messages;
        let exists = |id: &MessageId| messages.iter().any(|message| message.id == *id);
        self.reactions.retain(|(id, _)| exists(id));
        self.pins.retain(exists);
        self.previews.retain(|id, _| exists(id));
        self.forget_orphan_files();
    }

    fn channel_of(&self, id: MessageId) -> Option<ChannelId> {
        self.messages
            .iter()
            .find(|message| message.id == id)
            .map(|message| message.channel_id)
    }
}

impl ReactionReader for MemoryStore {
    fn reactions_of(&self, message: MessageId) -> Result<Vec<Reaction>, StoreError> {
        Ok(self
            .reactions
            .iter()
            .filter(|(id, _)| *id == message)
            .map(|(_, reaction)| *reaction)
            .collect())
    }

    fn reactors(
        &self,
        message: MessageId,
        emoji: Emoji,
        limit: usize,
    ) -> Result<Vec<Reactor>, StoreError> {
        self.reactions_of(message)?
            .into_iter()
            .filter(|reaction| reaction.emoji == emoji)
            .take(limit)
            .map(|reaction| {
                Ok(Reactor {
                    user_id: reaction.user_id,
                    nickname: self.nickname_of(reaction.user_id)?,
                })
            })
            .collect()
    }
}

impl ReactionWriter for MemoryStore {
    fn insert_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError> {
        if self.channel_of(message).is_none() {
            return Err(StoreError::Corrupt("reaction to an unknown message".into()));
        }
        if self.reactions.contains(&(message, reaction)) {
            return Ok(false);
        }
        self.reactions.push((message, reaction));
        Ok(true)
    }

    fn delete_reaction(
        &mut self,
        message: MessageId,
        reaction: Reaction,
    ) -> Result<bool, StoreError> {
        let before = self.reactions.len();
        self.reactions.retain(|row| *row != (message, reaction));
        Ok(self.reactions.len() < before)
    }

    fn clear_reaction(&mut self, message: MessageId, emoji: Emoji) -> Result<bool, StoreError> {
        let before = self.reactions.len();
        self.reactions
            .retain(|(id, reaction)| *id != message || reaction.emoji != emoji);
        Ok(self.reactions.len() < before)
    }
}

impl PinReader for MemoryStore {
    fn pinned_count(&self, channel: ChannelId) -> Result<usize, StoreError> {
        Ok(self
            .pins
            .iter()
            .filter(|id| self.channel_of(**id) == Some(channel))
            .count())
    }

    fn pinned_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.pins
            .iter()
            .rev()
            .filter(|id| self.channel_of(**id) == Some(channel))
            .filter(|id| before.is_none_or(|before| **id < before))
            .filter(|id| floor.is_none_or(|floor| floor.admits(**id)))
            .take(limit)
            .filter_map(|id| self.message(*id).transpose())
            .collect()
    }

    fn pinned_ids(
        &self,
        channel: ChannelId,
        floor: Option<HistoryFloor>,
    ) -> Result<Vec<MessageId>, StoreError> {
        let pinned = self.pinned_before(channel, None, floor, self.pins.len())?;
        Ok(pinned.iter().map(|message| message.id).collect())
    }
}

impl PinWriter for MemoryStore {
    fn insert_pin(&mut self, message: MessageId) -> Result<(), StoreError> {
        if self.channel_of(message).is_none() || !self.pins.insert(message) {
            return Err(StoreError::Corrupt("pin impossible".into()));
        }
        Ok(())
    }

    fn delete_pin(&mut self, message: MessageId) -> Result<bool, StoreError> {
        Ok(self.pins.remove(&message))
    }
}
