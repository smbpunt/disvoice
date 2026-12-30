//! Administration menu and voice moderation (F13, F26, F40, F41, F57,
//! F73, F108 to F111, F119, F438, F469 to F473): labels, input rules, confirmations and
//! names of the requests, to explain a refusal of the server.

use disvoice_protocol::{
    ChannelAudience, FeatureState, FrameRate, HistoryMode, PlaybackPolicy, Role, ServerAccess,
    SharePolicy, VideoDefinition,
};

use super::{Lang, en, fr};
use crate::app::BanChoice;

/// Administration or moderation request, named in a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminAction {
    /// Bitrate of a voice channel (F26).
    Bitrate,
    /// History of a channel (F57).
    History,
    /// Access to a channel (F73).
    Audience,
    /// Right to share the screen (F119).
    SharePolicy,
    /// Formatting of a channel (F199).
    Formatting,
    /// Role change.
    SetRole,
    /// Removal of the server password.
    RemovePassword,
    /// Creation of a category.
    CreateCategory,
    /// Creation of a channel.
    CreateChannel,
    /// Rename of a category or a channel.
    Rename,
    /// Move of a category.
    MoveCategory,
    /// Move of a channel.
    MoveChannel,
    /// Deletion of a category.
    DeleteCategory,
    /// Deletion of a channel.
    DeleteChannel,
    /// Kick.
    Kick,
    /// Ban (F41).
    Ban,
    /// Rename of the server.
    RenameServer,
    /// Change of the server password.
    SetPassword,
    /// Microphone cut by an admin (F108).
    ServerMute,
    /// Microphone restored.
    ServerUnmute,
    /// Move of a participant (F110).
    MoveVoice,
    /// Removal from voice (F111).
    RemoveFromVoice,
    /// Attenuation of the priority speaker (F438).
    PriorityAttenuation,
    /// Right to turn on one's webcam (F469).
    WebcamPolicy,
    /// Limits of the videos (F475).
    VideoLimits,
    /// Right to launch music and videos (F541).
    PlaybackPolicy,
    /// Music and videos on or off for the server (F542).
    PlaybackSwitch,
    /// State of the music program, asked for (F546).
    PlaybackStatus,
}

/// Short label of the administration menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminLabel {
    /// Name of a request, also the label of its setting.
    Action(AdminAction),
    /// Server disconnected during the action.
    NotConnected,
    /// Rule of the category and channel names.
    NameRule,
    /// Rule of the server name.
    ServerNameRule,
    /// Rule of the server password.
    PasswordRule,
    /// Ban duration beyond the limit.
    DurationTooLong,
    /// Ban duration badly written.
    DurationInvalid,
    /// Access to the server.
    Access(ServerAccess),
    /// Channel without a category.
    NoCategory,
    /// Title of the history of a channel.
    HistoryTitle,
    /// History of a channel.
    HistoryMode(HistoryMode),
    /// Title of the access to a channel.
    AudienceTitle,
    /// Access to a channel.
    ChannelAudience(ChannelAudience),
    /// Title of the chat formatting of a channel.
    FormattingTitle,
    /// Title of the right to send files in a channel.
    FilesTitle,
    /// Title of the bitrate of a voice channel.
    BitrateTitle,
    /// Title of the category of a channel to create.
    CategoryTitle,
    /// Hint of the handle of a category or a channel (F581).
    MoveHint,
    /// Title of the right to share the screen in a channel.
    ShareRight,
    /// Who may share their screen or turn on their webcam in a channel.
    SharePolicy(SharePolicy),
    /// Title of the right to turn on one's webcam in a channel (F469).
    WebcamRight,
    /// Title of the right to launch music and videos in a channel (F541), and
    /// of their switch for the server (F542).
    PlaybackTitle,
    /// Who may launch music and videos in a channel.
    PlaybackPolicy(PlaybackPolicy),
    /// Music and videos on or off for the server.
    PlaybackSwitch(FeatureState),
    /// Title of the limits of the shares (F472).
    ShareLimits,
    /// Title of the limits of the webcams (F470, F473).
    WebcamLimits,
    /// Title of the largest definition.
    MaxDefinition,
    /// Title of the highest frame rate.
    MaxFrameRate,
    /// Title of the maximum bitrate.
    MaxBitrate,
    /// Title of the maximum number of webcams in a channel.
    WebcamsPerChannel,
    /// Definition of a video.
    Definition(VideoDefinition),
    /// Images per second.
    FrameRate(FrameRate),
    /// Button that gives this role.
    GiveRole(Role),
    /// Ban duration offered.
    BanChoice(BanChoice),
    /// Channels tab.
    ChannelsTab,
    /// Members tab.
    MembersTab,
    /// Server tab.
    ServerTab,
    /// Field of the server name.
    ServerName,
    /// Button that renames the server.
    RenameServer,
    /// Field of the new password.
    NewPassword,
    /// Button that removes the password.
    MakePublic,
    /// Button that changes the password.
    SetPassword,
    /// New text channel.
    TextKind,
    /// New voice channel.
    VoiceKind,
    /// Placeholder of the name of a new channel (F582).
    NewChannel,
    /// Opens the field of a new category, and its placeholder (F582).
    NewCategory,
    /// Tooltip of the pencil of a category or a channel.
    RenameHint,
    /// Tooltip of the trash of a channel (F580).
    DeleteChannelHint,
    /// Tooltip of the trash of a category: its channels stay (F580).
    DeleteCategoryHint,
    /// Tooltip of the gear of a channel (F583).
    ChannelSettings,
    /// Tooltip of the cross of the settings of a channel.
    CloseSettings,
    /// In place of the settings, no channel chosen (F583).
    NoChannelChosen,
    /// A text channel.
    TextChannel,
    /// A voice channel.
    VoiceChannel,
    /// Group of the settings of a channel: who sees it, who sends files.
    AccessGroup,
    /// Group: history and formatting.
    MessagesGroup,
    /// Group: how long files and messages stay.
    KeepGroup,
    /// Group: bitrate.
    VoiceGroup,
    /// Group: screen shares, webcams, music and videos.
    MediaGroup,
    /// Title of the online members, in capitals.
    Online,
    /// Button that kicks a member.
    KickButton,
    /// Button that opens the ban of a member.
    StartBan,
    /// Button that confirms the ban.
    ConfirmBan,
    /// Field of the duration, in capitals.
    DurationHint,
    /// Closes the page (F575).
    BackToServer,
    /// The server is away (F579).
    Reconnecting,
}

impl AdminLabel {
    /// Text in the given language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::admin::label(self),
            Lang::En => en::admin::label(self),
        }
    }
}

/// Sentence of the administration menu, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminText {
    /// Refusal of the server: the request and the reason.
    Failed {
        /// Refused request.
        action: AdminAction,
        /// Reason of the refusal.
        reason: String,
    },
    /// Confirmation before kicking this member.
    ConfirmKick(String),
    /// Title of the menu, with the server name.
    Title(String),
    /// Title of the ban of this member.
    BanWho(String),
}

impl AdminText {
    /// Text in the given language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::admin::text(self),
            Lang::En => en::admin::text(self),
        }
    }
}
