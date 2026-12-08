//! Réglages audio persistés (F20–F24, F60, F99, F100, F126, F144) :
//! réglages personnels (sons d'interface, mode d'activation, touche de
//! push-to-talk et raccourcis du micro et du casque compris) et volumes par utilisateur, tenus par serveur
//! puisque les identifiants d'utilisateur sont propres à chaque serveur.
//! Le volume des voix de la barre d'appel (F182) y est aussi.
//! S'y ajoutent deux réglages d'affichage : la place de la fenêtre du
//! partage regardé (F154) et les réglages audio avancés ouverts ou repliés
//! (F146). Type pur, plus une couche fichier fine.
//!
//! Les fichiers des versions précédentes se relisent : l'ancienne case
//! « Réduction de bruit » devient « Standard » ou « Désactivée », et le
//! niveau « Avancée » retombe sur « Standard » dans un client construit sans
//! la feature `deepfilter` (F126, F128).

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use super::viewer_window::WindowPlacement;
use super::voice_volume::VoiceVolume;
use crate::address::ServerAddress;
use crate::audio::{AudioSettings, InputBinding, UserVolume};
use crate::files::{Visibility, write_atomic};
use crate::i18n::{Lang, SettingsLabel};
use crate::input::Shortcuts;

/// Nom du fichier des réglages audio dans le dossier du client.
pub(crate) const AUDIO_FILE: &str = "audio.json";

/// Volumes locaux des utilisateurs d'un serveur (F24).
pub(crate) type Volumes = BTreeMap<UserId, UserVolume>;

/// Réglages audio avancés de l'onglet « Audio et micro » : repliés ou
/// ouverts (F146). Repliés par défaut, y compris pour un fichier d'une
/// version précédente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disclosure {
    /// Repliés sous « Afficher les réglages avancés ».
    #[default]
    Collapsed,
    /// Ouverts, avec « Masquer les réglages avancés ».
    Expanded,
}

impl Disclosure {
    /// L'autre état.
    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Collapsed => Self::Expanded,
            Self::Expanded => Self::Collapsed,
        }
    }

    /// Libellé du lien dans la langue de l'interface.
    pub fn toggle_text(self, lang: Lang) -> &'static str {
        SettingsLabel::AdvancedToggle(self).text(lang)
    }
}

/// Erreur de lecture ou d'écriture des réglages audio.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AudioPrefsError {
    /// Lecture ou écriture du fichier.
    #[error("fichier des réglages audio : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible ou hors bornes.
    #[error("réglages audio invalides : {0}")]
    Invalid(String),
}

/// Réglages audio de l'utilisateur.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AudioPrefs {
    /// Réglages personnels ; leurs volumes par utilisateur restent vides,
    /// ceux de chaque serveur sont dans `volumes`.
    pub(crate) audio: AudioSettings,
    /// Touche de push-to-talk (F100), tant qu'aucune n'est choisie : aucune.
    pub(crate) push_to_talk: Option<InputBinding>,
    /// Raccourcis du micro et du casque (F143, F144) ; ceux du système par
    /// défaut, y compris pour un fichier d'une version précédente.
    pub(crate) shortcuts: Shortcuts,
    /// Dernière place de la fenêtre du partage regardé (F154), gardée d'un
    /// lancement à l'autre. Illisible ou absurde : aucune place gardée,
    /// sans perdre les autres réglages.
    #[serde(deserialize_with = "lenient")]
    pub(crate) viewer_window: Option<WindowPlacement>,
    /// Réglages audio avancés ouverts ou repliés (F146), gardés d'un
    /// lancement à l'autre. Illisible : repliés, sans perdre les autres
    /// réglages.
    #[serde(deserialize_with = "lenient")]
    pub(crate) advanced: Disclosure,
    /// Volume des voix de la barre d'appel (F182), gardé d'un lancement à
    /// l'autre. Illisible ou au-delà de 100 % : 100 %, sans perdre les
    /// autres réglages.
    #[serde(deserialize_with = "lenient")]
    pub(crate) voice_volume: VoiceVolume,
    /// Volumes par utilisateur, par adresse de serveur.
    volumes: BTreeMap<String, Volumes>,
}

/// Champ relu sans faire échouer le fichier : une valeur invalide (pour
/// la place de la fenêtre, taille nulle ou négative, champ manquant ; pour
/// les réglages avancés, autre chose que `collapsed` ou `expanded` ; pour
/// les réglages d'interface, un choix inconnu) vaut la valeur par défaut.
pub(super) fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl AudioPrefs {
    /// Volumes réglés sur un serveur.
    pub(crate) fn volumes(&self, server: &ServerAddress) -> Volumes {
        self.volumes
            .get(&server.to_string())
            .cloned()
            .unwrap_or_default()
    }

    /// Volume d'un utilisateur d'un serveur (100 % par défaut).
    pub(crate) fn volume(&self, server: &ServerAddress, user: UserId) -> UserVolume {
        self.volumes
            .get(&server.to_string())
            .and_then(|volumes| volumes.get(&user))
            .copied()
            .unwrap_or_default()
    }

    /// Règle le volume d'un utilisateur d'un serveur ; 100 % n'est pas
    /// retenu.
    pub(crate) fn set_volume(&mut self, server: &ServerAddress, user: UserId, volume: UserVolume) {
        let key = server.to_string();
        let volumes = self.volumes.entry(key.clone()).or_default();
        if volume == UserVolume::NORMAL {
            volumes.remove(&user);
        } else {
            volumes.insert(user, volume);
        }
        if volumes.is_empty() {
            self.volumes.remove(&key);
        }
    }

    /// Réglages du moteur audio pour le vocal d'un serveur (ou sans
    /// serveur : test du micro).
    pub(crate) fn engine_settings(&self, server: Option<&ServerAddress>) -> AudioSettings {
        AudioSettings {
            user_volumes: server
                .map(|server| self.volumes(server))
                .unwrap_or_default(),
            ..self.audio.clone()
        }
    }

    /// Relit les réglages du dossier ; valeurs par défaut s'il n'y en a pas.
    pub(crate) fn load(dir: &Path) -> Result<Self, AudioPrefsError> {
        let path = dir.join(AUDIO_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let mut prefs: Self = serde_json::from_str(&text)
            .map_err(|error| AudioPrefsError::Invalid(error.to_string()))?;
        prefs.audio.user_volumes.clear();
        Ok(prefs)
    }

    /// Enregistre les réglages dans le dossier.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), AudioPrefsError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| AudioPrefsError::Invalid(error.to_string()))?;
        write_atomic(&dir.join(AUDIO_FILE), text.as_bytes(), Visibility::Default)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
