//! Administration menu and voice moderation (F13, F26, F40, F41, F57,
//! F73, F108 to F111, F119, F438): labels, input rules, confirmations and
//! names of the requests, to explain a refusal of the server.

use disvoice_protocol::{ChannelAudience, HistoryMode, Role, ServerAccess, SharePolicy};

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
    /// History of a channel.
    HistoryMode(HistoryMode),
    /// Access to a channel.
    ChannelAudience(ChannelAudience),
    /// Right to share the screen in a channel.
    SharePolicy(SharePolicy),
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
    /// Title of the categories, in capitals.
    Categories,
    /// Title of the channels, in capitals.
    Channels,
    /// Channel to put in the next category.
    NextCategory,
    /// New text channel.
    TextKind,
    /// New voice channel.
    VoiceKind,
    /// Category of the new channel, in capitals.
    ParentCategory,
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
    /// Confirmation before deleting this category.
    ConfirmDeleteCategory(String),
    /// Confirmation before deleting this channel.
    ConfirmDeleteChannel(String),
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
