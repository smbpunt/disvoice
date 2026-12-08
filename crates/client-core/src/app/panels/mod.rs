//! Panneaux ouverts par-dessus l'écran, un à la fois : page de réglages à
//! onglets, administration, jeton admin, fiche d'un utilisateur. Chaque
//! panneau ne laisse passer que ses propres actions. Aussi : le menu sur le
//! nom du serveur (F65), qui dépend du rôle.

pub(crate) mod admin;
pub(crate) mod identity;
pub(crate) mod settings;

use std::path::PathBuf;

use disvoice_protocol::{Role, UserId};

use super::field_text::FieldText;
use super::intent::{AdminIntent, Field, Intent, Slider};
use super::view::ServerMenuItem;
use crate::i18n::{SettingsLabel, Translated};
use crate::servers::ServerId;
use admin::AdminPanel;
pub(crate) use settings::{DeviceList, SettingsPanel};

/// Saisie du jeton admin du premier démarrage (F42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenPanel {
    pub(crate) server: ServerId,
    pub(crate) token: FieldText,
    pub(crate) error: Option<Translated>,
    /// Jeton envoyé, réponse attendue.
    pub(crate) sent: bool,
}

/// Fiche d'un utilisateur : volume local (F24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UserCard {
    pub(crate) server: ServerId,
    pub(crate) user: UserId,
}

/// Panneau ouvert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Panel {
    Settings(Box<SettingsPanel>),
    Admin(Box<AdminPanel>),
    Token(TokenPanel),
    User(UserCard),
}

impl Panel {
    /// Page de réglages, si c'est elle qui est ouverte.
    pub(crate) fn settings_mut(&mut self) -> Option<&mut SettingsPanel> {
        match self {
            Self::Settings(settings) => Some(settings),
            Self::Admin(_) | Self::Token(_) | Self::User(_) => None,
        }
    }

    /// L'action est-elle possible avec ce panneau ouvert ? Les commandes
    /// vocales (micro, casque, raccrocher) restent toujours accessibles.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        // Le vocal et le partage d'écran restent à portée sous un panneau.
        if matches!(
            intent,
            Intent::Cancel
                | Intent::DismissOutside
                | Intent::ToggleMic
                | Intent::ToggleDeafen
                | Intent::LeaveVoice
                | Intent::Share(_)
                | Intent::Slide(Slider::ShareVolume | Slider::VoiceVolume, _)
                | Intent::Nudge(Slider::ShareVolume | Slider::VoiceVolume, _)
        ) {
            return true;
        }
        match self {
            Self::Settings(settings) => settings.accepts(intent),
            Self::User(card) => match intent {
                Intent::Moderate(action) => action.target() == card.user,
                other => matches!(
                    other,
                    Intent::Slide(Slider::UserVolume(user), _)
                        | Intent::Nudge(Slider::UserVolume(user), _) if *user == card.user
                ),
            },
            Self::Token(_) => matches!(
                intent,
                Intent::Edit(Field::AdminToken, _)
                    | Intent::Submit(Field::AdminToken)
                    | Intent::RedeemToken
            ),
            Self::Admin(_) => match intent {
                Intent::Edit(field, _) | Intent::Submit(field) => admin::owns(*field),
                other => matches!(other, Intent::Admin(action) if *action != AdminIntent::Open),
            },
        }
    }
}

/// Entrées du menu sur le nom du serveur (F65) : l'administration pour un
/// admin, la saisie du jeton admin pour un membre.
pub(crate) fn server_menu(role: Role, invite: bool) -> Vec<ServerMenuItem> {
    let copy = invite.then_some(ServerMenuItem::CopyInvite);
    let by_role = match role {
        Role::Admin => ServerMenuItem::Administration,
        Role::Member => ServerMenuItem::AdminToken,
    };
    copy.into_iter().chain([by_role]).collect()
}

/// Chemin saisi, s'il est utilisable : absolu, une fois les blancs ôtés ;
/// sinon, ce qu'il faut corriger.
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

    /// F65 : le menu du serveur dépend du rôle.
    #[test]
    fn server_menu_follows_the_role() {
        assert_eq!(
            server_menu(Role::Admin, false),
            [ServerMenuItem::Administration]
        );
        assert_eq!(
            server_menu(Role::Member, false),
            [ServerMenuItem::AdminToken]
        );
        // F104 : tout membre copie le lien, dès que l'empreinte est connue.
        for (role, own) in [
            (Role::Admin, ServerMenuItem::Administration),
            (Role::Member, ServerMenuItem::AdminToken),
        ] {
            assert_eq!(server_menu(role, true), [ServerMenuItem::CopyInvite, own]);
        }
    }

    /// F61, F142, F147 : chaque onglet ne laisse passer que ses actions ;
    /// changer d'onglet et les commandes vocales passent toujours.
    #[test]
    fn each_tab_accepts_its_own_actions() {
        let mut revisions = Revisions::default();
        let mut settings = SettingsPanel::new();
        let intents = [
            Intent::ToggleCues,
            Intent::EditShortcut(crate::input::ShortcutLine::PushToTalk),
            Intent::SetTheme(crate::app::ThemeChoice::Light),
            Intent::ExportIdentity,
            Intent::ExportLogs(PathBuf::from("/tmp")),
        ];
        let accepted = |settings: &SettingsPanel| {
            let panel = Panel::Settings(Box::new(settings.clone()));
            intents.clone().map(|intent| panel.accepts(&intent))
        };
        assert_eq!(accepted(&settings), [true, false, false, false, false]);
        for (index, tab) in SettingsTab::ALL.into_iter().enumerate() {
            settings.show(tab, &mut revisions);
            let expected: [bool; 5] = std::array::from_fn(|other| other == index);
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
