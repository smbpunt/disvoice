//! Actions of the "Channels" tab of the admin menu (F13, F26, F57, F73, F119,
//! F199, F236, F469, F541).

use disvoice_protocol::{
    Bitrate, CategoryId, ChannelAudience, ChannelFormatting, ChannelId, FilePolicy, HistoryMode,
    PlaybackPolicy, SharePolicy,
};

use crate::app::intent::Step;
use crate::app::view::ChannelKindView;

/// Category or channel targeted by an admin action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTarget {
    /// Category.
    Category(CategoryId),
    /// Channel.
    Channel(ChannelId),
}

/// Action of the "Channels" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminChannelIntent {
    /// Opens the field of a new category (F582).
    NewCategory,
    /// Closes that field, and nothing else.
    CancelCategory,
    /// Creates a category named by [`Field::NewCategory`].
    CreateCategory,
    /// Type of the next channel created.
    SetNewChannelKind(ChannelKindView),
    /// Category of the next channel created (`None`: no category).
    SetNewChannelCategory(Option<CategoryId>),
    /// Creates a channel named by [`Field::NewChannel`].
    CreateChannel,
    /// The gear: the settings of this channel (F583).
    OpenSettings(ChannelId),
    /// Closes the settings of the channel.
    CloseSettings,
    /// Moves a category or a channel up or down among its neighbors.
    Move(AdminTarget, Step),
    /// Puts a channel in this category (`None`: no category), after its
    /// channels.
    MoveToCategory(ChannelId, Option<CategoryId>),
    /// Deletes a category or a channel: what the second press of its trash
    /// sends (F569).
    Delete(AdminTarget),
    /// Bitrate of a voice channel (F26).
    SetChannelBitrate(ChannelId, Bitrate),
    /// History of a channel: full or since arrival (F57).
    SetChannelHistory(ChannelId, HistoryMode),
    /// Channel for everyone or reserved to admins (F73).
    SetChannelAudience(ChannelId, ChannelAudience),
    /// Right to share the screen in a voice channel (F119).
    SetChannelShare(ChannelId, SharePolicy),
    /// Right to turn on one's webcam in a voice channel (F469).
    SetChannelWebcam(ChannelId, SharePolicy),
    /// Right to launch music and videos in a voice channel (F541).
    SetChannelPlayback(ChannelId, PlaybackPolicy),
    /// Formatting of a channel's chat: enabled or disabled (F199).
    SetChannelFormatting(ChannelId, ChannelFormatting),
    /// Who may send files in a channel: everyone, admins, nobody (F236).
    SetChannelFiles(ChannelId, FilePolicy),
}
