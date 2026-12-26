//! The changes of the layout that an admin can ask for.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelFormatting, ChannelId, ChannelName,
    ChannelType, FilePolicy, HistoryMode, PlaybackPolicy, Position, Retention, SharePolicy,
};

/// Layout change requested by an admin.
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
