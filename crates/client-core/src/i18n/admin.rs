//! Administration menu and voice moderation (F13, F26, F40, F41, F57,
//! F73, F108 to F111, F119, F438, F469 to F473): labels, input rules, confirmations and
//! names of the requests, to explain a refusal of the server.

use disvoice_protocol::{
    ChannelAction, FeatureState, FrameRate, HistoryMode, ServerAccess, VideoDefinition,
};

use super::{GifLabel, Lang, LinkPreviewLabel, RolesLabel, ServerThemeLabel, StorageLabel, en, fr};
use crate::app::{AdminTab, BanChoice};

/// Administration or moderation request, named in a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminAction {
    /// Bitrate of the voice channels (F26).
    Bitrate,
    /// History of the channels (F57).
    History,
    /// Formatting of the chat (F199).
    Formatting,
    /// How long files or messages are kept (F258).
    Retention,
    /// Roles that may do this in the channels (F604).
    Allowed(ChannelAction),
    /// Every setting of a category or a channel given back (F612).
    ResetSettings,
    /// Role given or taken away.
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
    /// End of a ban before its time (F585).
    LiftBan,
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
    /// Limits of the videos (F475).
    VideoLimits,
    /// Music and videos on or off for the server (F542).
    PlaybackSwitch,
    /// State of the music program, asked for (F546).
    PlaybackStatus,
    /// Creation of a role (F592).
    CreateRole,
    /// Rename of a role.
    RenameRole,
    /// Colour of a role.
    RoleColor,
    /// Parent of a role.
    RoleParent,
    /// Right given to a role, or taken back.
    RoleRight,
    /// Move of a role (F595).
    MoveRole,
    /// Deletion of a role (F596).
    DeleteRole,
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
    /// Title of the chat formatting of a channel.
    FormattingTitle,
    /// Title of the bitrate of a voice channel.
    BitrateTitle,
    /// Title of the category of a channel to create.
    CategoryTitle,
    /// Hint of the handle of a category or a channel (F581).
    MoveHint,
    /// Title of the switch of music and videos for the server (F542).
    PlaybackTitle,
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
    /// Placeholder of the name of a new role (F592).
    NewRole,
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
    /// Group: history and formatting.
    MessagesGroup,
    /// Group: how long files and messages stay.
    KeepGroup,
    /// Group: bitrate.
    VoiceGroup,
    /// Button that kicks a member.
    KickButton,
    /// Button that opens the ban of a member.
    StartBan,
    /// Button that confirms the ban.
    ConfirmBan,
    /// Placeholder of the duration typed.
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
    /// Title of the menu, with the server name.
    Title(String),
    /// The tab shown is no longer open to me (F601).
    TabLost(AdminTab),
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

/// Name of a tab of the administration page.
pub fn tab_name(tab: AdminTab, lang: Lang) -> &'static str {
    match tab {
        AdminTab::Channels => AdminLabel::ChannelsTab.text(lang),
        AdminTab::Roles => RolesLabel::Tab.text(lang),
        AdminTab::Members => AdminLabel::MembersTab.text(lang),
        AdminTab::Server => AdminLabel::ServerTab.text(lang),
        AdminTab::Gifs => GifLabel::Tab.text(lang),
        AdminTab::Storage => StorageLabel::Tab.text(lang),
        AdminTab::LinkPreviews => LinkPreviewLabel::Tab.text(lang),
        AdminTab::Theme => ServerThemeLabel::Tab.text(lang),
    }
}
