//! Counters of unread messages, mentions and replies of the known state (F35,
//! F115, F152, F215), read from each channel's chat.

use disvoice_protocol::{ChannelId, MessageId};

use super::ServerState;
use super::chat::ChannelChat;

impl ServerState {
    /// Notes locally the reading up to `message_id` (to also send to the
    /// server through `Connection::mark_read`).
    pub fn mark_read(&mut self, channel_id: ChannelId, message_id: MessageId) {
        self.chat_mut(channel_id).mark_read(message_id);
    }

    /// Unread messages of a channel (F35).
    pub fn unread(&self, channel_id: ChannelId) -> u64 {
        self.chats.get(&channel_id).map_or(0, ChannelChat::unread)
    }

    /// Unread messages of the whole server, conversations included (F35,
    /// F324).
    pub fn total_unread(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread).sum()
    }

    /// Unread messages of a channel that mention the user, `@all` included
    /// (F115): the total of the badges (F152).
    pub fn unread_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::unread_mentions)
    }

    /// Unread messages of the server that mention them, `@all` included
    /// (F115), conversations included.
    pub fn total_unread_mentions(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread_mentions).sum()
    }

    /// Unread messages of a channel that mention them by `@nickname` (F152).
    pub fn unread_personal_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::personal_mentions)
    }

    /// Unread messages of a channel that reply to one of my messages without
    /// mentioning me (F215).
    #[cfg(feature = "share")]
    pub(crate) fn unread_replies(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::unread_replies)
    }

    /// Unread messages of a channel that carry `@all` (F152).
    pub fn unread_everyone_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::everyone_mentions)
    }
}
