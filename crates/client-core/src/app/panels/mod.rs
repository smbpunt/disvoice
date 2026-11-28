//! Panneaux ouverts par-dessus l'écran, un à la fois : réglages audio,
//! administration, identité, jeton admin, fiche d'un utilisateur. Chaque
//! panneau ne laisse passer que ses propres actions.

pub(crate) mod admin;
pub(crate) mod identity;

use std::path::PathBuf;

use disvoice_protocol::UserId;

use super::field_text::FieldText;
use super::intent::{AdminIntent, Field, Intent, Slider};
use crate::audio::DeviceInfo;
use crate::servers::ServerId;
use admin::AdminPanel;
use identity::IdentityPanel;

/// Liste de périphériques proposée (F22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DeviceList {
    /// Énumération en cours.
    Loading,
    /// Périphériques d'entrée et de sortie disponibles.
    Ready {
        inputs: Vec<DeviceInfo>,
        outputs: Vec<DeviceInfo>,
    },
    /// Énumération impossible.
    Failed(String),
}

/// Réglages audio (F20, F22, F23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettingsPanel {
    pub(crate) devices: DeviceList,
}

/// Saisie du jeton admin du premier démarrage (F42).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenPanel {
    pub(crate) server: ServerId,
    pub(crate) token: FieldText,
    pub(crate) error: Option<String>,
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
    Settings(SettingsPanel),
    Admin(Box<AdminPanel>),
    Identity(IdentityPanel),
    Token(TokenPanel),
    User(UserCard),
}

impl Panel {
    /// L'action est-elle possible avec ce panneau ouvert ? Les commandes
    /// vocales (micro, casque, raccrocher) restent toujours accessibles.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        if matches!(
            intent,
            Intent::Cancel | Intent::ToggleMic | Intent::ToggleDeafen | Intent::LeaveVoice
        ) {
            return true;
        }
        match self {
            Self::Settings(_) => matches!(
                intent,
                Intent::Slide(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::Nudge(Slider::Threshold | Slider::Gain | Slider::CueVolume, _)
                    | Intent::SelectInput(_)
                    | Intent::SelectOutput(_)
                    | Intent::ToggleNoiseSuppression
                    | Intent::ToggleEchoCancellation
                    | Intent::ToggleCues
            ),
            Self::User(card) => matches!(
                intent,
                Intent::Slide(Slider::UserVolume(user), _)
                    | Intent::Nudge(Slider::UserVolume(user), _) if *user == card.user
            ),
            Self::Identity(_) => matches!(
                intent,
                Intent::Edit(Field::IdentityPath, _)
                    | Intent::Submit(Field::IdentityPath)
                    | Intent::PathChosen(_)
                    | Intent::ExportIdentity
                    | Intent::ImportIdentity
                    | Intent::ConfirmImport
            ),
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

/// Chemin saisi, s'il est utilisable : absolu, une fois les blancs ôtés.
pub(crate) fn parse_path(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text.trim());
    if text.trim().is_empty() {
        Err("Indiquez le chemin du fichier".to_owned())
    } else if !path.is_absolute() {
        Err("Indiquez un chemin complet (ex. /Users/moi/identite.json)".to_owned())
    } else {
        Ok(path)
    }
}
