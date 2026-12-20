//! Panels opened over the screen, one at a time: tabbed settings
//! page, administration, admin token, member card. Each
//! panel lets through only its own actions. Also: the menu on the
//! server name (F65), which depends on the role.

pub(crate) mod admin;
pub(crate) mod direct;
pub(crate) mod identity;
pub(crate) mod profile;
pub(crate) mod settings;
pub(crate) mod storage;

use std::path::PathBuf;

use disvoice_protocol::Role;

use super::field_text::FieldText;
use super::intent::DirectIntent;
use super::intent::{AdminIntent, Field, Intent, Slider};
use super::model::groups::GroupPanel;
use super::model::member_card::MemberCard;
use super::view::ServerMenuItem;
use crate::i18n::{SettingsLabel, Translated};
use crate::servers::ServerId;
use admin::AdminPanel;
pub(crate) use settings::{DeviceList, SettingsPanel};

/// First-start admin token input (F42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenPanel {
    pub(crate) server: ServerId,
    pub(crate) token: FieldText,
    pub(crate) error: Option<Translated>,
    /// Token sent, response awaited.
    pub(crate) sent: bool,
}

/// Open panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Panel {
    Settings(Box<SettingsPanel>),
    Admin(Box<AdminPanel>),
    Token(TokenPanel),
    /// Card of a member (F306), floating near the click.
    MemberCard(Box<MemberCard>),
    /// Member picker or name of a group (F318, F321).
    Group(Box<GroupPanel>),
}

impl Panel {
    /// Does the panel hide the chat? Only the settings page, which takes
    /// the whole window; the cards and boxes leave it in sight behind
    /// their scrim (I2).
    pub(crate) fn covers_chat(&self) -> bool {
        match self {
            Self::Settings(_) => true,
            Self::Admin(_) | Self::Token(_) | Self::MemberCard(_) | Self::Group(_) => false,
        }
    }

    /// Settings page, if it is the one that is open.
    pub(crate) fn settings_mut(&mut self) -> Option<&mut SettingsPanel> {
        match self {
            Self::Settings(settings) => Some(settings),
            Self::Admin(_) | Self::Token(_) | Self::MemberCard(_) | Self::Group(_) => None,
        }
    }

    /// Is the action possible with this panel open? The voice
    /// commands (microphone, headset, hang up) always remain accessible.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        // Voice and screen share stay within reach under a panel.
        if matches!(
            intent,
            Intent::Cancel
                | Intent::DismissOutside
                | Intent::ToggleMic
                | Intent::ToggleDeafen
                | Intent::LeaveVoice
                | Intent::Share(_)
                | Intent::Slide(Slider::ShareVolume | Slider::VoiceVolume, _)
        ) || intent.reports_drawing()
        {
            return true;
        }
        match self {
            Self::Settings(settings) => settings.accepts(intent),
            Self::MemberCard(card) => card.accepts(intent),
            Self::Group(_) => matches!(
                intent,
                Intent::Direct(
                    DirectIntent::Pick(_) | DirectIntent::ConfirmPick | DirectIntent::ConfirmRename
                ) | Intent::Edit(Field::MemberQuery | Field::GroupName, _)
                    | Intent::Submit(Field::MemberQuery | Field::GroupName)
            ),
            Self::Token(_) => matches!(
                intent,
                Intent::Edit(Field::AdminToken, _)
                    | Intent::Submit(Field::AdminToken)
                    | Intent::RedeemToken
            ),
            Self::Admin(_) => match intent {
                Intent::Edit(field, _) | Intent::Submit(field) => admin::owns(*field),
                Intent::Gifs(action) => action.in_admin_menu(),
                Intent::Storage(_) => true,
                other => matches!(other, Intent::Admin(action) if *action != AdminIntent::Open),
            },
        }
    }
}

/// Entries of the menu on the server name (F65): administration for an
/// admin, admin token input for a member, then "Notifications" (F342)
/// and "Remove this server" for everyone.
pub(crate) fn server_menu(role: Role, invite: bool) -> Vec<ServerMenuItem> {
    let copy = invite.then_some(ServerMenuItem::CopyInvite);
    let by_role = match role {
        Role::Admin => ServerMenuItem::Administration,
        Role::Member => ServerMenuItem::AdminToken,
    };
    copy.into_iter()
        .chain([
            by_role,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove,
        ])
        .collect()
}

/// Path typed, if usable: absolute, once the blanks are removed;
/// otherwise, what to correct.
pub(crate) fn parse_path(text: &str) -> Result<PathBuf, SettingsLabel> {
    let path = PathBuf::from(text.trim());
    if text.trim().is_empty() {
        Err(SettingsLabel::PathMissing)
    } else if !path.is_absolute() {
        Err(SettingsLabel::PathNotAbsolute)
    } else {
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::field_text::Revisions;
    use crate::app::intent::{LogLevelFilter, SettingsTab};

    /// F65: the server menu depends on the role; "Remove this server"
    /// is there for everyone (R4).
    #[test]
    fn server_menu_follows_the_role() {
        use ServerMenuItem::{AdminToken, Administration, CopyInvite, Notifications, Remove};
        assert_eq!(
            server_menu(Role::Admin, false),
            [Administration, Notifications, Remove]
        );
        assert_eq!(
            server_menu(Role::Member, false),
            [AdminToken, Notifications, Remove]
        );
        // F104: every member copies the link, as soon as the fingerprint is known.
        for (role, own) in [(Role::Admin, Administration), (Role::Member, AdminToken)] {
            assert_eq!(
                server_menu(role, true),
                [CopyInvite, own, Notifications, Remove]
            );
        }
    }

    /// F61, F142, F147: each tab lets through only its actions;
    /// changing tab and the voice commands always go through.
    #[test]
    fn each_tab_accepts_its_own_actions() {
        let mut revisions = Revisions::default();
        let mut settings = SettingsPanel::new();
        let intents = [
            Intent::Cues(crate::app::intent::CueIntent::ToggleAll),
            Intent::EditShortcut(crate::input::ShortcutLine::PushToTalk),
            Intent::Notify(crate::app::intent::NotifyIntent::TogglePreview),
            Intent::SetTheme(crate::app::ThemeChoice::Light),
            Intent::ExportIdentity,
            Intent::ExportLogs(PathBuf::from("/tmp")),
        ];
        let accepted = |settings: &SettingsPanel| {
            let panel = Panel::Settings(Box::new(settings.clone()));
            intents.clone().map(|intent| panel.accepts(&intent))
        };
        assert_eq!(
            accepted(&settings),
            [true, false, false, false, false, false]
        );
        for (index, tab) in SettingsTab::ALL.into_iter().enumerate() {
            settings.show(tab, &mut revisions);
            let expected: [bool; 6] = std::array::from_fn(|other| other == index);
            assert_eq!(accepted(&settings), expected, "{tab:?}");
        }
        let logs = Intent::FilterLogs(LogLevelFilter::Warn);
        assert!(Panel::Settings(Box::new(settings.clone())).accepts(&logs));
        let panel = Panel::Settings(Box::new(settings));
        for intent in [
            Intent::ShowSettingsTab(SettingsTab::Audio),
            Intent::Cancel,
            Intent::ToggleMic,
            Intent::LeaveVoice,
        ] {
            assert!(panel.accepts(&intent), "{intent:?}");
        }
        assert!(!panel.accepts(&Intent::OpenAddServer));
        assert!(!panel.accepts(&Intent::ToggleServerMenu));
    }
}
