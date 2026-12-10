//! Category and channel management requests (F13, F26, F53, F73),
//! reserved for admins. The server then broadcasts `layout_changed` to
//! everyone, with the channels they see.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelId, ChannelName, ChannelType,
    ClientMessage, HistoryMode, Position, SharePolicy,
};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Creates a category in last position.
    pub async fn create_category(&mut self, name: CategoryName) -> Result<(), ConnectionError> {
        self.request(ClientMessage::CreateCategory { name }).await
    }

    /// Renames a category.
    pub async fn rename_category(
        &mut self,
        category_id: CategoryId,
        name: CategoryName,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RenameCategory { category_id, name })
            .await
    }

    /// Moves a category; the others shift.
    pub async fn move_category(
        &mut self,
        category_id: CategoryId,
        position: Position,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MoveCategory {
            category_id,
            position,
        })
        .await
    }

    /// Deletes a category; its channels become uncategorised.
    pub async fn delete_category(
        &mut self,
        category_id: CategoryId,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteCategory { category_id })
            .await
    }

    /// Creates a voice or text channel (F11) in last position of its category.
    pub async fn create_channel(
        &mut self,
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::CreateChannel {
            category_id,
            name,
            channel_type,
        })
        .await
    }

    /// Renomme un canal.
    pub async fn rename_channel(
        &mut self,
        channel_id: ChannelId,
        name: ChannelName,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RenameChannel { channel_id, name })
            .await
    }

    /// Moves a channel, possibly to another category.
    pub async fn move_channel(
        &mut self,
        channel_id: ChannelId,
        category_id: Option<CategoryId>,
        position: Position,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MoveChannel {
            channel_id,
            category_id,
            position,
        })
        .await
    }

    /// Deletes a channel and its history.
    pub async fn delete_channel(&mut self, channel_id: ChannelId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteChannel { channel_id })
            .await
    }

    /// Sets the bitrate of a voice channel (F26).
    pub async fn set_channel_bitrate(
        &mut self,
        channel_id: ChannelId,
        bitrate: Bitrate,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelBitrate {
            channel_id,
            bitrate,
        })
        .await
    }

    /// Sets the history of a channel: full or since arrival (F53).
    pub async fn set_channel_history(
        &mut self,
        channel_id: ChannelId,
        history: HistoryMode,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelHistory {
            channel_id,
            history,
        })
        .await
    }

    /// Sets the right to share one's screen of a voice channel (F119).
    pub async fn set_channel_share(
        &mut self,
        channel_id: ChannelId,
        share: SharePolicy,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelShare { channel_id, share })
            .await
    }

    /// Makes a channel admin-only or gives it back to everyone (F73).
    pub async fn set_channel_audience(
        &mut self,
        channel_id: ChannelId,
        audience: ChannelAudience,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelAudience {
            channel_id,
            audience,
        })
        .await
    }
}
