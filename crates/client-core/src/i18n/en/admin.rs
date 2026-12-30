//! Administration, in English.

use disvoice_protocol::{
    ChannelAudience, FeatureState, FrameRate, HistoryMode, PlaybackPolicy, Role, ServerAccess,
    SharePolicy,
};

use crate::app::BanChoice;
use crate::i18n::FormattingLabel;
use crate::i18n::admin::{AdminAction, AdminLabel, AdminText};
use crate::i18n::launcher::definition;

pub(crate) fn label(label: AdminLabel) -> &'static str {
    match label {
        AdminLabel::Action(action) => action_label(action),
        AdminLabel::NotConnected => "Not connected to the server",
        AdminLabel::NameRule => "The name must be 1 to 64 characters, on one line",
        AdminLabel::ServerNameRule => "The server name must be 1 to 64 characters",
        AdminLabel::PasswordRule => "The password must be 1 to 128 characters, on one line",
        AdminLabel::DurationTooLong => "Duration too long (10 years at most)",
        AdminLabel::DurationInvalid => {
            "Invalid duration: a number followed by m, h or d (e.g. 2h, 3d)"
        }
        AdminLabel::Access(ServerAccess::Public) => "Public server",
        AdminLabel::Access(ServerAccess::PasswordProtected) => "Password-protected server",
        AdminLabel::NoCategory => "No category",
        AdminLabel::HistoryTitle => "History",
        AdminLabel::AudienceTitle => "Who sees the channel",
        AdminLabel::FormattingTitle => "Formatting",
        AdminLabel::FilesTitle => "Who sends files",
        AdminLabel::BitrateTitle => "Bitrate",
        AdminLabel::CategoryTitle => "Category",
        AdminLabel::MoveHint => "Drag to reorder, or arrows ↑ ↓",
        AdminLabel::ShareRight => "Screen sharing",
        AdminLabel::HistoryMode(HistoryMode::Full) => "Full",
        AdminLabel::HistoryMode(HistoryMode::SinceJoin) => "Since joining",
        AdminLabel::ChannelAudience(ChannelAudience::Everyone) => "Everyone",
        AdminLabel::ChannelAudience(ChannelAudience::Admins) => "Admins only",
        AdminLabel::WebcamRight => "Webcams",
        AdminLabel::SharePolicy(SharePolicy::Everyone) => "Everyone",
        AdminLabel::SharePolicy(SharePolicy::Admins) => "Admins only",
        AdminLabel::SharePolicy(SharePolicy::Nobody) => "Nobody",
        AdminLabel::PlaybackTitle => "Music and videos",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Everyone) => "Everyone",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Admins) => "Admins only",
        AdminLabel::PlaybackPolicy(PlaybackPolicy::Nobody) => "Nobody",
        AdminLabel::PlaybackSwitch(FeatureState::Enabled) => "On",
        AdminLabel::PlaybackSwitch(FeatureState::Disabled) => "Off",
        AdminLabel::ShareLimits => "Screen shares",
        AdminLabel::WebcamLimits => "Webcams",
        AdminLabel::MaxDefinition => "Maximum resolution",
        AdminLabel::MaxFrameRate => "Maximum frame rate",
        AdminLabel::MaxBitrate => "Maximum bitrate",
        AdminLabel::WebcamsPerChannel => "Number per channel",
        AdminLabel::FrameRate(FrameRate::Fps30) => "30 fps",
        AdminLabel::FrameRate(FrameRate::Fps60) => "60 fps",
        AdminLabel::Definition(value) => definition(value),
        AdminLabel::GiveRole(Role::Member) => "Demote",
        AdminLabel::GiveRole(Role::Admin) => "Promote",
        AdminLabel::BanChoice(choice) => ban_choice(choice),
        AdminLabel::ChannelsTab => "Channels",
        AdminLabel::MembersTab => "Members",
        AdminLabel::ServerTab => "Server",
        AdminLabel::ServerName => "Server name",
        AdminLabel::RenameServer => "Rename server",
        AdminLabel::NewPassword => "New password",
        AdminLabel::MakePublic => "Make public",
        AdminLabel::SetPassword => "Set password",
        AdminLabel::TextKind => "Text",
        AdminLabel::VoiceKind => "Voice",
        AdminLabel::NewChannel => "Channel name",
        AdminLabel::NewCategory => "New category",
        AdminLabel::RenameHint => "Rename",
        AdminLabel::DeleteChannelHint => "Delete the channel and its whole history",
        AdminLabel::DeleteCategoryHint => "Delete the category; its channels stay",
        AdminLabel::ChannelSettings => "Channel settings",
        AdminLabel::CloseSettings => "Close the settings",
        AdminLabel::NoChannelChosen => "Open the settings of a channel from the list.",
        AdminLabel::TextChannel => "Text channel",
        AdminLabel::VoiceChannel => "Voice channel",
        AdminLabel::AccessGroup => "Access",
        AdminLabel::MessagesGroup => "Messages",
        AdminLabel::KeepGroup => "How long things stay",
        AdminLabel::VoiceGroup => "Voice",
        AdminLabel::MediaGroup => "Sharing and media",
        AdminLabel::Online => "ONLINE",
        AdminLabel::KickButton => "Kick",
        AdminLabel::StartBan => "Ban…",
        AdminLabel::ConfirmBan => "Ban",
        AdminLabel::DurationHint => "DURATION (E.G. 45M, 2H, 3D)",
        AdminLabel::BackToServer => "Back to server",
        AdminLabel::Reconnecting => "Reconnecting…",
    }
}

fn action_label(action: AdminAction) -> &'static str {
    match action {
        AdminAction::Bitrate => "Channel bitrate",
        AdminAction::History => "Channel history",
        AdminAction::Audience => "Channel access",
        AdminAction::Formatting => super::formatting::label(FormattingLabel::Request),
        AdminAction::SharePolicy => "Screen sharing permission",
        AdminAction::SetRole => "Role change",
        AdminAction::RemovePassword => "Password removal",
        AdminAction::CreateCategory => "Category creation",
        AdminAction::CreateChannel => "Channel creation",
        AdminAction::Rename => "Renaming",
        AdminAction::MoveCategory => "Category move",
        AdminAction::MoveChannel => "Channel move",
        AdminAction::DeleteCategory => "Category deletion",
        AdminAction::DeleteChannel => "Channel deletion",
        AdminAction::Kick => "Kick",
        AdminAction::Ban => "Ban",
        AdminAction::RenameServer => "Server renaming",
        AdminAction::SetPassword => "Password change",
        AdminAction::ServerMute => "Mute mic",
        AdminAction::ServerUnmute => "Unmute mic",
        AdminAction::MoveVoice => "Move",
        AdminAction::RemoveFromVoice => "Removal from voice",
        AdminAction::WebcamPolicy => "Webcam permission",
        AdminAction::PlaybackPolicy => "Music and video permission",
        AdminAction::PlaybackSwitch => "Server music and videos",
        AdminAction::PlaybackStatus => "State of the music program",
        AdminAction::VideoLimits => "Video limits",
        AdminAction::PriorityAttenuation => "Priority speaker attenuation",
    }
}

fn ban_choice(choice: BanChoice) -> &'static str {
    match choice {
        BanChoice::Hour => "1 hour",
        BanChoice::Day => "1 day",
        BanChoice::Week => "7 days",
        BanChoice::Month => "30 days",
        BanChoice::Custom => "Other duration",
        BanChoice::Permanent => "Permanent",
    }
}

pub(crate) fn text(text: &AdminText) -> String {
    match text {
        AdminText::Failed { action, reason } => format!("{}: {reason}", action_label(*action)),
        AdminText::ConfirmKick(name) => format!("Kick {name}? They can come back."),
        AdminText::Title(server) => format!("Administration — {server}"),
        AdminText::BanWho(name) => format!("Ban {name}:"),
    }
}
