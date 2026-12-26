//! Actions of the admin menu (F13, F26, F40, F41, F57, F73, F119, F469 to F473,
//! F541, F542)
//! and of a participant's voice moderation (F108, F110, F111).

use disvoice_protocol::{
    Bitrate, CategoryId, ChannelAudience, ChannelFormatting, ChannelId, FeatureState, FrameRate,
    HistoryMode, PlaybackPolicy, PriorityAttenuation, Role, ServerMute, ShareDefinition,
    SharePolicy, UserId, VideoBitrate, WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};

use super::Step;
use crate::app::view::ChannelKindView;

/// Tab of the admin menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTab {
    /// Categories and channels (F13, F26).
    Channels,
    /// Members: kick, ban, promote (F41).
    Members,
    /// Server name and password.
    Server,
    /// GIF library: import, rename, remove, enable (F251, F252).
    Gifs,
    /// Storage, cleanups and quotas (F255 to F259).
    Storage,
    /// Link previews: switch and lists of domains (F398 to F400).
    LinkPreviews,
    /// Theme of the server (F506).
    Theme,
}

/// Category or channel targeted by an admin action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdminTarget {
    /// Category.
    Category(CategoryId),
    /// Channel.
    Channel(ChannelId),
}

/// Ban duration offered (F41).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BanChoice {
    /// One hour.
    Hour,
    /// One day.
    Day,
    /// One week.
    Week,
    /// Thirty days.
    Month,
    /// Duration typed in [`Field::BanDuration`].
    Custom,
    /// Permanent.
    Permanent,
}

impl BanChoice {
    /// All the choices, in display order.
    pub const ALL: [BanChoice; 6] = [
        BanChoice::Hour,
        BanChoice::Day,
        BanChoice::Week,
        BanChoice::Month,
        BanChoice::Custom,
        BanChoice::Permanent,
    ];
}

/// One limit of the videos of the server, at its new value (F470, F472,
/// F473, F475).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoLimit {
    /// Largest definition of a share.
    ShareDefinition(ShareDefinition),
    /// Highest frame rate of a share.
    ShareFrameRate(FrameRate),
    /// Maximum bitrate of a share.
    ShareBitrate(VideoBitrate),
    /// Maximum number of webcams in a channel.
    WebcamsPerChannel(WebcamsPerChannel),
    /// Largest definition of a webcam.
    WebcamDefinition(WebcamDefinition),
    /// Maximum bitrate of a webcam.
    WebcamBitrate(WebcamBitrate),
}

/// Action of the admin menu (F13, F26, F40, F41), reserved to
/// admins; the server remains the sole judge of rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminIntent {
    /// Opens the menu for the displayed server.
    Open,
    /// Changes tab.
    ShowTab(AdminTab),
    /// Creates a category named by [`Field::NewCategory`].
    CreateCategory,
    /// Type of the next channel created.
    SetNewChannelKind(ChannelKindView),
    /// Category of the next channel created (`None`: no category).
    SetNewChannelCategory(Option<CategoryId>),
    /// Creates a channel named by [`Field::NewChannel`].
    CreateChannel,
    /// Starts renaming a category or a channel.
    StartRename(AdminTarget),
    /// Validates the new name typed in [`Field::Rename`].
    ConfirmRename,
    /// Moves a category or a channel up or down among its neighbors.
    Move(AdminTarget, Step),
    /// Puts a channel in this category (`None`: no category), after its
    /// channels.
    MoveToCategory(ChannelId, Option<CategoryId>),
    /// Deletes a category or a channel, after confirmation.
    Delete(AdminTarget),
    /// Bitrate of a voice channel (F26).
    SetChannelBitrate(ChannelId, Bitrate),
    /// Attenuation of the priority speaker (F438).
    SetAttenuation(PriorityAttenuation),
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
    /// Switches music and videos on or off for the whole server (F542).
    SetPlaybackEnabled(FeatureState),
    /// Changes one limit of the videos, the others unchanged (F475).
    SetVideoLimit(VideoLimit),
    /// Formatting of a channel's chat: enabled or disabled (F199).
    SetChannelFormatting(ChannelId, ChannelFormatting),
    /// Who may send files in a channel: everyone, admins, nobody (F236).
    SetChannelFiles(ChannelId, disvoice_protocol::FilePolicy),
    /// Kicks a user, after confirmation.
    Kick(UserId),
    /// Opens the choice of a user's ban duration.
    StartBan(UserId),
    /// Chooses the duration of the ban in progress.
    SelectBan(BanChoice),
    /// Validates the ban in progress.
    ConfirmBan,
    /// Promotes or demotes a user.
    SetRole(UserId, Role),
    /// Renames the server with [`Field::ServerName`].
    RenameServer,
    /// Protects the server with the password of [`Field::ServerPassword`].
    SetPassword,
    /// Makes the server public (without a password).
    MakePublic,
    /// Confirms the pending action (deletion, kick).
    Confirm,
}

/// Voice moderation of a participant (F108, F110, F111), offered to
/// admins only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Moderation {
    /// Mutes or restores their microphone (F108).
    ServerMute(UserId, ServerMute),
    /// Moves them to another voice channel (F110).
    Move(UserId, ChannelId),
    /// Removes them from voice; they stay connected (F111).
    RemoveFromVoice(UserId),
}

impl Moderation {
    /// Targeted user.
    pub fn target(self) -> UserId {
        match self {
            Self::ServerMute(user, _) | Self::Move(user, _) | Self::RemoveFromVoice(user) => user,
        }
    }
}
