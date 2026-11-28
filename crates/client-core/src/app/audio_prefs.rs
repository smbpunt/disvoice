//! Réglages audio persistés (F20–F24, F60) : réglages personnels (sons
//! d'interface compris) et volumes par
//! utilisateur, tenus par serveur puisque les identifiants d'utilisateur
//! sont propres à chaque serveur. Type pur, plus une couche fichier fine.

use std::collections::BTreeMap;
use std::path::Path;

use disvoice_protocol::UserId;
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::audio::{AudioSettings, UserVolume};
use crate::files::{Visibility, write_atomic};

/// Nom du fichier des réglages audio dans le dossier du client.
pub(crate) const AUDIO_FILE: &str = "audio.json";

/// Volumes locaux des utilisateurs d'un serveur (F24).
pub(crate) type Volumes = BTreeMap<UserId, UserVolume>;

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
    /// Volumes par utilisateur, par adresse de serveur.
    volumes: BTreeMap<String, Volumes>,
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
mod tests {
    use super::*;
    use crate::audio::{CueVolume, MicGain, MuteState, Toggle};

    fn address(text: &str) -> ServerAddress {
        text.parse().unwrap()
    }

    /// F24 : un même identifiant n'a pas le même volume sur deux serveurs.
    #[test]
    fn volumes_are_kept_per_server() {
        let (a, b) = (address("a.example.org"), address("b.example.org"));
        let user = UserId::new(7).unwrap();
        let mut prefs = AudioPrefs::default();
        prefs.set_volume(&a, user, UserVolume::from_percent(150).unwrap());
        assert_eq!(prefs.volume(&a, user).percent(), 150);
        assert_eq!(prefs.volume(&b, user), UserVolume::NORMAL);
        assert_eq!(prefs.engine_settings(Some(&b)).user_volumes.len(), 0);
        assert_eq!(prefs.engine_settings(Some(&a)).user_volumes.len(), 1);
        prefs.set_volume(&a, user, UserVolume::NORMAL);
        assert_eq!(prefs, AudioPrefs::default());
    }

    #[test]
    fn saved_then_reloaded() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(AudioPrefs::load(dir.path()).unwrap(), AudioPrefs::default());
        let mut prefs = AudioPrefs::default();
        prefs.audio.gain = MicGain::from_db(4.0).unwrap();
        prefs.audio.noise_suppression = Toggle::Off;
        prefs.audio.mute = MuteState::MicMuted;
        prefs.audio.cues = Toggle::Off;
        prefs.audio.cue_volume = CueVolume::from_percent(70).unwrap();
        let user = UserId::new(3).unwrap();
        prefs.set_volume(
            &address("a.example.org"),
            user,
            UserVolume::from_percent(40).unwrap(),
        );
        prefs.save(dir.path()).unwrap();
        assert_eq!(AudioPrefs::load(dir.path()).unwrap(), prefs);
    }

    #[test]
    fn invalid_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(AUDIO_FILE), "{\"audio\":{\"gain\":99}}").unwrap();
        assert!(matches!(
            AudioPrefs::load(dir.path()),
            Err(AudioPrefsError::Invalid(_))
        ));
    }
}
