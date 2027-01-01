//! Messages read and unread counts in memory.

use disvoice_protocol::{ChannelId, MessageId, UnreadCount, UserId};

use crate::chat::{Notice, ReadStateStore, is_unread, notice};
use crate::storage::StoreError;
use crate::storage::memory::MemoryStore;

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

    fn unread_counts(&self, user: UserId) -> Result<Vec<UnreadCount>, StoreError> {
        let mut counts: Vec<UnreadCount> = Vec::new();
        for message in &self.messages {
            let last_read = self.read_states.get(&(user, message.channel_id)).copied();
            let note = message.note.as_ref();
            let Some(floor) = self.access.since(message.channel_id, user) else {
                continue;
            };
            if !is_unread(message.id, note, message.author_id, user, last_read, floor) {
                continue;
            }
            // A single counter per message (F152, F215).
            let quoted_author = message
                .reply_to
                .and_then(|id| self.stored(id))
                .filter(|quoted| quoted.channel_id == message.channel_id)
                .map(|quoted| quoted.author_id);
            let kind = notice(&message.mentions, user, quoted_author);
            let (mention, everyone, reply) = match kind {
                Notice::Mention => (1, 0, 0),
                Notice::Everyone => (0, 1, 0),
                Notice::Reply => (0, 0, 1),
                Notice::Nothing => (0, 0, 0),
            };
            match counts
                .iter_mut()
                .find(|c| c.channel_id == message.channel_id)
            {
                Some(count) => {
                    count.count += 1;
                    count.mentions += mention;
                    count.everyone_mentions += everyone;
                    count.replies += reply;
                }
                None => counts.push(UnreadCount {
                    channel_id: message.channel_id,
                    count: 1,
                    mentions: mention,
                    everyone_mentions: everyone,
                    replies: reply,
                }),
            }
        }
        counts.sort_by_key(|count| count.channel_id);
        Ok(counts)
    }
}
