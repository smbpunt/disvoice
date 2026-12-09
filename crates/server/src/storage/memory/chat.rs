//! Messages, mentions et non-lus en mémoire.

use disvoice_protocol::{
    ChannelId, ChatMessage, MentionSet, MessageBody, MessageId, PinState, Timestamp, UnreadCount,
    UserId,
};

use super::MemoryStore;
use crate::chat::{
    ChannelLookup, MentionDirectory, MentionProfile, MessageDraft, MessageReader, MessageWriter,
    ReadStateStore, is_unread,
};
use crate::rights::{ChannelPolicy, HistoryFloor, Viewer};
use crate::storage::StoreError;

/// Message tel que stocké : le pseudo de l'auteur est lu à l'affichage.
#[derive(Debug, Clone)]
pub(super) struct StoredMessage {
    id: MessageId,
    pub(super) channel_id: ChannelId,
    author_id: UserId,
    body: MessageBody,
    created_at: Timestamp,
    edited_at: Option<Timestamp>,
    mentions: MentionSet,
}

impl MemoryStore {
    /// Identifiant du dernier message existant (0 : aucun).
    pub(super) fn last_message_id(&self) -> u64 {
        self.messages
            .iter()
            .map(|message| message.id.get())
            .max()
            .unwrap_or(0)
    }

    fn display(&self, stored: &StoredMessage) -> Result<ChatMessage, StoreError> {
        let author = self
            .users
            .iter()
            .find(|user| user.id == stored.author_id)
            .ok_or_else(|| StoreError::Corrupt("auteur inconnu".into()))?;
        Ok(ChatMessage {
            id: stored.id,
            channel_id: stored.channel_id,
            author_id: stored.author_id,
            author_nickname: author.nickname.clone(),
            body: stored.body.clone(),
            created_at: stored.created_at,
            edited_at: stored.edited_at,
            mentions: stored.mentions.clone(),
            reply: None,
            pin: PinState::Unpinned,
        })
    }
}

impl ChannelLookup for MemoryStore {
    fn channel_policy(&self, id: ChannelId) -> Result<Option<ChannelPolicy>, StoreError> {
        Ok(self
            .layout
            .channels
            .iter()
            .find(|channel| channel.id == id)
            .map(ChannelPolicy::of))
    }
}

impl MessageReader for MemoryStore {
    fn message(&self, id: MessageId) -> Result<Option<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .find(|message| message.id == id)
            .map(|message| self.display(message))
            .transpose()
    }

    fn messages_before(
        &self,
        channel: ChannelId,
        before: Option<MessageId>,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .rev()
            .filter(|message| message.channel_id == channel)
            .filter(|message| before.is_none_or(|before| message.id < before))
            .filter(|message| floor.is_none_or(|floor| floor.admits(message.id)))
            .take(limit)
            .map(|message| self.display(message))
            .collect()
    }

    fn messages_after(
        &self,
        channel: ChannelId,
        after: MessageId,
        floor: Option<HistoryFloor>,
        limit: usize,
    ) -> Result<Vec<ChatMessage>, StoreError> {
        self.messages
            .iter()
            .filter(|message| message.channel_id == channel && message.id > after)
            .filter(|message| floor.is_none_or(|floor| floor.admits(message.id)))
            .take(limit)
            .map(|message| self.display(message))
            .collect()
    }
}

impl MessageWriter for MemoryStore {
    fn insert_message(&mut self, draft: &MessageDraft) -> Result<MessageId, StoreError> {
        // Identifiants jamais réutilisés, comme AUTOINCREMENT.
        let last = self.messages.last().map_or(0, |message| message.id.get());
        let id = MessageId::new(last.max(self.highest_deleted_message_id) + 1)
            .map_err(|error| StoreError::Corrupt(error.to_string()))?;
        self.messages.push(StoredMessage {
            id,
            channel_id: draft.channel_id,
            author_id: draft.author_id,
            body: draft.body.clone(),
            created_at: draft.created_at,
            edited_at: None,
            mentions: MentionSet::none(),
        });
        Ok(id)
    }

    fn update_message(
        &mut self,
        id: MessageId,
        body: &MessageBody,
        edited_at: Timestamp,
    ) -> Result<(), StoreError> {
        if let Some(message) = self.messages.iter_mut().find(|message| message.id == id) {
            message.body = body.clone();
            message.edited_at = Some(edited_at);
        }
        Ok(())
    }

    fn delete_message(&mut self, id: MessageId) -> Result<(), StoreError> {
        self.highest_deleted_message_id = self.highest_deleted_message_id.max(id.get());
        self.messages.retain(|message| message.id != id);
        Ok(())
    }

    fn set_mentions(&mut self, id: MessageId, mentions: &MentionSet) -> Result<(), StoreError> {
        if let Some(message) = self.messages.iter_mut().find(|message| message.id == id) {
            message.mentions = mentions.clone();
        }
        Ok(())
    }
}

impl MentionDirectory for MemoryStore {
    fn mention_profiles(&self) -> Result<Vec<MentionProfile>, StoreError> {
        Ok(self
            .users
            .iter()
            .map(|user| MentionProfile {
                user_id: user.id,
                nickname: user.nickname.clone(),
                viewer: Viewer::new(self.role_by_key(&user.public_key), user.history_floor),
            })
            .collect())
    }
}

impl ReadStateStore for MemoryStore {
    fn last_read(&self, user: UserId, channel: ChannelId) -> Result<Option<MessageId>, StoreError> {
        Ok(self.read_states.get(&(user, channel)).copied())
    }

    fn set_last_read(
        &mut self,
        user: UserId,
        channel: ChannelId,
        message: MessageId,
    ) -> Result<(), StoreError> {
        self.read_states.insert((user, channel), message);
        Ok(())
    }

    fn unread_counts(
        &self,
        user: UserId,
        floor: HistoryFloor,
    ) -> Result<Vec<UnreadCount>, StoreError> {
        let mut counts: Vec<UnreadCount> = Vec::new();
        for message in &self.messages {
            let last_read = self.read_states.get(&(user, message.channel_id)).copied();
            if !is_unread(message.id, message.author_id, user, last_read, floor) {
                continue;
            }
            // Les deux compteurs sont séparés (F152) : un message porte
            // soit `@tous`, soit des `@pseudo`, jamais les deux.
            let (mention, everyone) = match &message.mentions {
                MentionSet::Users { users } => (u64::from(users.contains(user)), 0),
                MentionSet::Everyone => (0, 1),
            };
            match counts
                .iter_mut()
                .find(|c| c.channel_id == message.channel_id)
            {
                Some(count) => {
                    count.count += 1;
                    count.mentions += mention;
                    count.everyone_mentions += everyone;
                }
                None => counts.push(UnreadCount {
                    channel_id: message.channel_id,
                    count: 1,
                    mentions: mention,
                    everyone_mentions: everyone,
                    replies: 0,
                }),
            }
        }
        counts.sort_by_key(|count| count.channel_id);
        Ok(counts)
    }
}
