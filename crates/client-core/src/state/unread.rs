//! Compteurs de non-lus, de mentions et de réponses de l'état connu (F35,
//! F115, F152, F215), lus dans le chat de chaque canal.

use disvoice_protocol::ChannelId;

use super::ServerState;
use super::chat::ChannelChat;

impl ServerState {
    /// Non-lus d'un canal (F35).
    pub fn unread(&self, channel_id: ChannelId) -> u64 {
        self.chats.get(&channel_id).map_or(0, ChannelChat::unread)
    }

    /// Non-lus de tout le serveur (F35).
    pub fn total_unread(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread).sum()
    }

    /// Non-lus d'un canal qui mentionnent l'utilisateur, `@tous` compris
    /// (F115) : le total des pastilles (F152).
    pub fn unread_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::unread_mentions)
    }

    /// Non-lus du serveur qui le mentionnent, `@tous` compris (F115).
    pub fn total_unread_mentions(&self) -> u64 {
        self.chats.values().map(ChannelChat::unread_mentions).sum()
    }

    /// Non-lus d'un canal qui le mentionnent par `@pseudo` (F152).
    pub fn unread_personal_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::personal_mentions)
    }

    /// Non-lus d'un canal qui répondent à un de mes messages sans me
    /// mentionner (F215).
    #[cfg(feature = "share")]
    pub(crate) fn unread_replies(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::unread_replies)
    }

    /// Non-lus d'un canal qui portent `@tous` (F152).
    pub fn unread_everyone_mentions(&self, channel_id: ChannelId) -> u64 {
        self.chats
            .get(&channel_id)
            .map_or(0, ChannelChat::everyone_mentions)
    }
}
