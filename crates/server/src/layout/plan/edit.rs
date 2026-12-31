//! The changes of the layout that one can ask for, and by which right.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelFormatting, ChannelId, ChannelName,
    ChannelType, FilePolicy, HistoryMode, PlaybackPolicy, Position, Retention, SharePolicy,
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
    /// New bitrate of a voice channel.
    SetChannelBitrate {
        channel_id: ChannelId,
        bitrate: Bitrate,
    },
    /// New history of a channel (F53, F57).
    SetChannelHistory {
        channel_id: ChannelId,
        history: HistoryMode,
    },
    /// New access of a channel (F73).
    SetChannelAudience {
        channel_id: ChannelId,
        audience: ChannelAudience,
    },
    /// New sharing right of a voice channel (F119).
    SetChannelShare {
        channel_id: ChannelId,
        share: SharePolicy,
    },
    /// New right to send a webcam in a voice channel (F469).
    SetChannelWebcam {
        channel_id: ChannelId,
        webcam: SharePolicy,
    },
    /// New right to launch music or a video in a voice channel (F541).
    SetChannelPlayback {
        channel_id: ChannelId,
        playback: PlaybackPolicy,
    },
    /// New chat formatting of a channel (F199).
    SetChannelFormatting {
        channel_id: ChannelId,
        formatting: ChannelFormatting,
    },
    /// Who sends files in a channel (F236).
    SetChannelFiles {
        channel_id: ChannelId,
        files: FilePolicy,
    },
    /// How long a channel keeps its files and its messages (F258).
    SetChannelRetention {
        channel_id: ChannelId,
        keep_files: Retention,
        keep_messages: Retention,
    },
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
            Self::SetChannelBitrate { .. }
            | Self::SetChannelHistory { .. }
            | Self::SetChannelAudience { .. }
            | Self::SetChannelShare { .. }
            | Self::SetChannelWebcam { .. }
            | Self::SetChannelPlayback { .. }
            | Self::SetChannelFormatting { .. }
            | Self::SetChannelFiles { .. }
            | Self::SetChannelRetention { .. } => Action::SetChannels,
        }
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
            Self::RenameChannel { channel_id, .. }
            | Self::DeleteChannel { channel_id }
            | Self::SetChannelBitrate { channel_id, .. }
            | Self::SetChannelHistory { channel_id, .. }
            | Self::SetChannelAudience { channel_id, .. }
            | Self::SetChannelShare { channel_id, .. }
            | Self::SetChannelWebcam { channel_id, .. }
            | Self::SetChannelPlayback { channel_id, .. }
            | Self::SetChannelFormatting { channel_id, .. }
            | Self::SetChannelFiles { channel_id, .. }
            | Self::SetChannelRetention { channel_id, .. } => (Some(*channel_id), None),
        }
    }
}
