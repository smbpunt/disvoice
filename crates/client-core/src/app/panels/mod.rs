//! Panels opened over the screen, one at a time: tabbed settings
//! page, administration, admin token, member card. Each
//! panel lets through only its own actions. Also: the menu on the
//! server name (F65), which depends on the role.

pub(crate) mod admin;
pub(crate) mod direct;
pub(crate) mod identity;
pub(crate) mod previews;
pub(crate) mod profile;
pub(crate) mod settings;
pub(crate) mod storage;

use std::path::PathBuf;

use disvoice_protocol::FeatureState;

use super::field_text::FieldText;
use super::intent::DirectIntent;
use super::intent::{AdminIntent, Field, Intent, MemberCardIntent, Slider};
use super::model::member_card::MemberCard;
use super::model::member_picker::MemberPicker;
use super::model::playback::MusicCard;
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
    /// Card of the music of a voice channel (F527), floating near the click.
    Music(MusicCard),
    /// Member picker or name of a group (F318, F321).
    Group(Box<MemberPicker>),
}

impl Panel {
    /// Does the panel hide the chat? The settings and the administration,
    /// which take the whole window (F575); the cards and boxes leave it in
    /// sight behind their scrim (I2).
    pub(crate) fn covers_chat(&self) -> bool {
        match self {
            Self::Settings(_) | Self::Admin(_) => true,
            Self::Token(_) | Self::MemberCard(_) | Self::Music(_) | Self::Group(_) => false,
        }
    }

    /// Settings page, if it is the one that is open.
    pub(crate) fn settings_mut(&mut self) -> Option<&mut SettingsPanel> {
        match self {
            Self::Settings(settings) => Some(settings),
            Self::Admin(_)
            | Self::Token(_)
            | Self::MemberCard(_)
            | Self::Music(_)
            | Self::Group(_) => None,
        }
    }

    /// Is the action possible with this panel open? The voice
    /// commands (microphone, headset, hang up) always remain accessible.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        // Voice, screen share, webcam and video stay within reach under a panel.
        if matches!(
            intent,
            Intent::Cancel
                | Intent::DismissOutside
                | Intent::ToggleMic
                | Intent::ToggleDeafen
                | Intent::LeaveVoice
                | Intent::Share(_)
                | Intent::Webcam(_)
                | Intent::Video(_)
                | Intent::Playback(_)
                | Intent::PlaybackOrder(..)
                | Intent::StepSlider(..)
                | Intent::Slide(
                    Slider::ShareVolume(_)
                        | Slider::VoiceVolume
                        | Slider::PlaybackVolume
                        | Slider::Shared(_),
                    _
                )
        ) || intent.reports_drawing()
        {
            return true;
        }
        match self {
            Self::Settings(settings) => settings.accepts(intent),
            Self::MemberCard(card) => card.accepts(intent),
            // Its buttons and its bars are among the above.
            Self::Music(_) => matches!(intent, Intent::MusicCard(_)),
            Self::Group(_) => matches!(
                intent,
                Intent::Direct(DirectIntent::Pick(_) | DirectIntent::ConfirmPick)
                    | Intent::Edit(Field::MemberQuery, _)
                    | Intent::Submit(Field::MemberQuery)
            ),
            Self::Token(_) => matches!(
                intent,
                Intent::Edit(Field::AdminToken, _)
                    | Intent::Submit(Field::AdminToken)
                    | Intent::RedeemToken
            ),
            Self::Admin(admin) => match (&admin.question, &admin.card) {
                (Some(question), _) => question.accepts(intent),
                (None, Some(card)) => card.accepts(intent),
                (None, None) => on_the_admin_page(intent),
            },
        }
    }
}

/// Its own actions, a member's card to open over it (F587) and the banner
/// (F575).
fn on_the_admin_page(intent: &Intent) -> bool {
    match intent {
        Intent::Edit(field, _) | Intent::Submit(field) => admin::owns(*field),
        Intent::Gifs(action) => action.in_admin_menu(),
        Intent::LinkPreview(action) => action.in_admin_menu(),
        Intent::Storage(_) | Intent::ServerTheme(_) | Intent::DismissNotice(_) => true,
        Intent::MemberCard(action) => matches!(action, MemberCardIntent::Open(..)),
        other => matches!(other, Intent::Admin(action) if *action != AdminIntent::Open),
    }
}

/// What the administration page is to me (F601).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuAccess {
    /// Every tab.
    Admin,
    /// Some tabs, without being an admin.
    SomeTabs,
    /// Nothing of it.
    NoTab,
}

/// Entries of the menu on the server name (F65): administration for whoever a
/// tab of it is open to (F601); the picture of the server when the server
/// enables it (F361, F366), for an admin; admin token input for anybody else
/// (X217); then "Notifications" (F342) and
/// "Remove this server" for everyone.
pub(crate) fn server_menu(
    access: MenuAccess,
    invite: bool,
    photo: FeatureState,
) -> Vec<ServerMenuItem> {
    let copy = invite.then_some(ServerMenuItem::CopyInvite);
    let admin = access == MenuAccess::Admin;
    let page = (access != MenuAccess::NoTab).then_some(ServerMenuItem::Administration);
    let token = (!admin).then_some(ServerMenuItem::AdminToken);
    let photo = (admin && photo == FeatureState::Enabled).then_some(ServerMenuItem::ServerPhoto);
    copy.into_iter()
        .chain(page)
        .chain(token)
        .chain(photo)
        .chain([ServerMenuItem::Notifications, ServerMenuItem::Remove])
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
        const ADMIN: MenuAccess = MenuAccess::Admin;
        const MEMBER: MenuAccess = MenuAccess::NoTab;
        use ServerMenuItem::{AdminToken, Administration, CopyInvite, Notifications, Remove};
        let off = FeatureState::Disabled;
        assert_eq!(
            server_menu(ADMIN, false, off),
            [Administration, Notifications, Remove]
        );
        assert_eq!(
            server_menu(MEMBER, false, off),
            [AdminToken, Notifications, Remove]
        );
        // F601, X217: a tab open without being an admin.
        assert_eq!(
            server_menu(MenuAccess::SomeTabs, false, FeatureState::Enabled),
            [Administration, AdminToken, Notifications, Remove]
        );
        // F104: every member copies the link, as soon as the fingerprint is known.
        for (access, own) in [(ADMIN, Administration), (MEMBER, AdminToken)] {
            assert_eq!(
                server_menu(access, true, off),
                [CopyInvite, own, Notifications, Remove]
            );
        }
    }

    /// F65, F361, F366: "Server picture" is in the menu of an admin of a
    /// server that enables it, never in a member's.
    #[test]
    fn the_server_picture_is_in_the_menu_of_an_admin_only() {
        const ADMIN: MenuAccess = MenuAccess::Admin;
        const MEMBER: MenuAccess = MenuAccess::NoTab;
        use ServerMenuItem::{AdminToken, Administration, Notifications, Remove, ServerPhoto};
        let on = FeatureState::Enabled;
        let admin = server_menu(ADMIN, false, on);
        assert_eq!(admin, [Administration, ServerPhoto, Notifications, Remove]);
        let member = server_menu(MEMBER, false, on);
        assert_eq!(member, [AdminToken, Notifications, Remove]);
        let disabled = server_menu(ADMIN, false, FeatureState::Disabled);
        assert!(!disabled.contains(&ServerPhoto));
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
