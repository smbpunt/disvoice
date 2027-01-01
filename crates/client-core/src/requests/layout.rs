//! Category and channel management requests (F13, F611), for who may manage
//! them. The server then broadcasts `layout_changed` to
//! everyone, with the channels they see.

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelId, ChannelName, ChannelType, ClientMessage, Position,
    SettingValue, SettingsRequest, SettingsScope,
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

    /// Deletes a category; its channels become uncategorised. Refused with
    /// `confirmation_required` if one opens or is kept for less time.
    pub async fn delete_category(
        &mut self,
        category_id: CategoryId,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteCategory {
            category_id,
            confirmed: None,
        })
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

    /// Moves a channel, possibly to another category. Refused with
    /// `confirmation_required` if it opens or is kept for less time.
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
            confirmed: None,
        })
        .await
    }

    /// Deletes a channel and its history.
    pub async fn delete_channel(&mut self, channel_id: ChannelId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteChannel { channel_id })
            .await
    }

    /// Gives a channel its own value of a setting (F611). Refused with
    /// `confirmation_required` if it is kept for less time.
    pub async fn set_channel_setting(
        &mut self,
        channel_id: ChannelId,
        value: SettingValue,
    ) -> Result<(), ConnectionError> {
        let scope = SettingsScope::Channel { channel_id };
        let request = SettingsRequest::SetSetting {
            scope,
            value,
            confirmed: None,
        };
        self.request(ClientMessage::Settings(request)).await
    }
}
