//! The changes of the layout that one can ask for, and by which right.

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelAction, ChannelId, ChannelName, ChannelType, Position,
    SettingKey, SettingValue, SettingsScope,
};

use crate::rights::Action;
use crate::server_info::Layout;

/// Layout change requested by someone, or by the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LayoutEdit {
    /// New category in last position.
    CreateCategory { name: CategoryName },
    /// New category name.
    RenameCategory {
        category_id: CategoryId,
        name: CategoryName,
    },
    /// New category position, bounded to the number of categories.
    MoveCategory {
        category_id: CategoryId,
        position: Position,
    },
    /// Deletion of a category; its channels go outside any category.
    DeleteCategory { category_id: CategoryId },
    /// New channel in last position of its category.
    CreateChannel {
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
    },
    /// New channel name.
    RenameChannel {
        channel_id: ChannelId,
        name: ChannelName,
    },
    /// Move of a channel, possibly to another category.
    MoveChannel {
        channel_id: ChannelId,
        category_id: Option<CategoryId>,
        position: Position,
    },
    /// Deletion of a channel (and of its history).
    DeleteChannel { channel_id: ChannelId },
    /// Value of its own for the server, a category or a channel (F611).
    SetSetting {
        scope: SettingsScope,
        value: SettingValue,
    },
    /// Value given back to what is above.
    ResetSetting {
        scope: SettingsScope,
        key: SettingKey,
    },
    /// Every value given back to what is above.
    ResetSettings { scope: SettingsScope },
}

impl LayoutEdit {
    /// What one must be allowed to do for it (F598, F599): a channel is
    /// managed by right, its settings are for the admins.
    pub(crate) fn action(&self) -> Action {
        match self {
            Self::CreateCategory { .. }
            | Self::RenameCategory { .. }
            | Self::MoveCategory { .. }
            | Self::DeleteCategory { .. }
            | Self::CreateChannel { .. }
            | Self::RenameChannel { .. }
            | Self::MoveChannel { .. }
            | Self::DeleteChannel { .. } => Action::ManageChannels,
            Self::SetSetting { .. } | Self::ResetSetting { .. } | Self::ResetSettings { .. } => {
                Action::SetChannels
            }
        }
    }

    /// Does it choose the roles that see one channel? They are on the screen of
    /// whoever does: it is the one way to open a channel without being asked
    /// (F609).
    pub(in crate::layout) fn chooses_who_sees(&self) -> bool {
        matches!(
            self,
            Self::SetSetting {
                scope: SettingsScope::Channel { .. },
                value: SettingValue::Allowed {
                    action: ChannelAction::View,
                    ..
                },
            }
        )
    }

    /// Are the channel and the category that it names in `seen`, what the
    /// requester sees?
    pub(super) fn is_within(&self, seen: &Layout) -> bool {
        let (channel, category) = self.names();
        channel.is_none_or(|id| seen.channels.iter().any(|known| known.id == id))
            && category.is_none_or(|id| seen.categories.iter().any(|known| known.id == id))
    }

    fn names(&self) -> (Option<ChannelId>, Option<CategoryId>) {
        match self {
            Self::CreateCategory { .. } => (None, None),
            Self::RenameCategory { category_id, .. }
            | Self::MoveCategory { category_id, .. }
            | Self::DeleteCategory { category_id } => (None, Some(*category_id)),
            Self::CreateChannel { category_id, .. } => (None, *category_id),
            Self::MoveChannel {
                channel_id,
                category_id,
                ..
            } => (Some(*channel_id), *category_id),
            Self::RenameChannel { channel_id, .. } | Self::DeleteChannel { channel_id } => {
                (Some(*channel_id), None)
            }
            Self::SetSetting { scope, .. }
            | Self::ResetSetting { scope, .. }
            | Self::ResetSettings { scope } => match scope {
                SettingsScope::Server => (None, None),
                SettingsScope::Category { category_id } => (None, Some(*category_id)),
                SettingsScope::Channel { channel_id } => (Some(*channel_id), None),
            },
        }
    }
}
