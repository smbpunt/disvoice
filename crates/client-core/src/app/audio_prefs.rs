//! Réglages audio persistés (F20–F24, F60, F99, F100, F126, F144) :
//! réglages personnels (sons d'interface, mode d'activation, touche de
//! push-to-talk et raccourcis du micro et du casque compris) et volumes par utilisateur, tenus par serveur
//! puisque les identifiants d'utilisateur sont propres à chaque serveur.
//! S'y ajoute la place de la fenêtre du partage regardé (F154), le seul
//! réglage d'affichage gardé. Type pur, plus une couche fichier fine.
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
use crate::address::ServerAddress;
use crate::audio::{AudioSettings, InputBinding, UserVolume};
use crate::files::{Visibility, write_atomic};
use crate::input::Shortcuts;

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
    /// Touche de push-to-talk (F100), tant qu'aucune n'est choisie : aucune.
    pub(crate) push_to_talk: Option<InputBinding>,
    /// Raccourcis du micro et du casque (F143, F144) ; ceux du système par
    /// défaut, y compris pour un fichier d'une version précédente.
    pub(crate) shortcuts: Shortcuts,
    /// Dernière place de la fenêtre du partage regardé (F154), gardée d'un
    /// lancement à l'autre. Illisible ou absurde : aucune place gardée,
    /// sans perdre les autres réglages.
    #[serde(deserialize_with = "lenient_placement")]
    pub(crate) viewer_window: Option<WindowPlacement>,
    /// Volumes par utilisateur, par adresse de serveur.
    volumes: BTreeMap<String, Volumes>,
}

/// Place de la fenêtre du partage relue sans faire échouer le fichier :
/// une valeur invalide (taille nulle ou négative, champ manquant) vaut
/// « pas de place gardée ».
fn lenient_placement<'de, D>(deserializer: D) -> Result<Option<WindowPlacement>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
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
    use crate::audio::{
        Activation, CueVolume, KeyName, MicGain, MouseButton, MuteState, NoiseReduction, Toggle,
    };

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
        prefs.audio.noise_reduction = NoiseReduction::Off;
        prefs.audio.activation = Activation::PushToTalk;
        prefs.push_to_talk = Some(InputBinding::Key(KeyName::new("f13").unwrap()));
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

    /// F154 : une place de la fenêtre du partage illisible ou absurde est
    /// oubliée, les réglages audio restent ; une place valide est relue.
    #[test]
    fn an_invalid_window_place_keeps_the_audio_settings() {
        let dir = tempfile::tempdir().unwrap();
        let place = |bounds: &str| {
            format!(
                "{{\"audio\":{{\"cue_volume\":70}},\"viewer_window\":\
                 {{\"screen\":\"a\",\"bounds\":{bounds}}}}}"
            )
        };
        for bounds in [
            r#"{"x":0,"y":0,"width":0,"height":5}"#,
            r#"{"x":0,"y":0,"width":-800,"height":600}"#,
            r#"{"x":0,"y":0}"#,
            r#""ailleurs""#,
        ] {
            std::fs::write(dir.path().join(AUDIO_FILE), place(bounds)).unwrap();
            let prefs = AudioPrefs::load(dir.path()).unwrap();
            assert_eq!(prefs.viewer_window, None, "{bounds}");
            assert_eq!(prefs.audio.cue_volume.percent(), 70, "{bounds}");
        }
        let valid = r#"{"x":-10,"y":20,"width":800,"height":600}"#;
        std::fs::write(dir.path().join(AUDIO_FILE), place(valid)).unwrap();
        let prefs = AudioPrefs::load(dir.path()).unwrap();
        let bounds = prefs.viewer_window.expect("place relue").bounds;
        assert_eq!((bounds.x(), bounds.width()), (-10, 800));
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

    /// F99 et F100 : le mode et la touche sont conservés d'un lancement à
    /// l'autre.
    #[test]
    fn activation_and_key_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = AudioPrefs::default();
        assert_eq!(prefs.audio.activation, Activation::Voice);
        assert_eq!(prefs.push_to_talk, None);
        prefs.audio.activation = Activation::PushToTalk;
        prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Back));
        prefs.save(dir.path()).unwrap();
        let reloaded = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(reloaded.audio.activation, Activation::PushToTalk);
        assert_eq!(
            reloaded.push_to_talk,
            Some(InputBinding::Mouse(MouseButton::Back))
        );
    }

    /// F144 : les raccourcis choisis, et un raccourci effacé, sont gardés
    /// d'un lancement à l'autre ; un fichier sans raccourci (version
    /// précédente) prend les valeurs par défaut du système.
    #[test]
    fn shortcuts_survive_a_restart() {
        use crate::input::{ModifierKey, Modifiers, Shortcut, ShortcutAction, Shortcuts};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(AUDIO_FILE), "{\"push_to_talk\":null}").unwrap();
        assert_eq!(
            AudioPrefs::load(dir.path()).unwrap().shortcuts,
            Shortcuts::default()
        );
        let mut prefs = AudioPrefs::default();
        let chosen = Shortcut::new(
            InputBinding::Mouse(MouseButton::Forward),
            Modifiers::from_keys([ModifierKey::Alt]),
        )
        .unwrap();
        prefs.shortcuts.set(ShortcutAction::ToggleMic, Some(chosen));
        prefs.shortcuts.set(ShortcutAction::ToggleDeafen, None);
        prefs.save(dir.path()).unwrap();
        let reloaded = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(reloaded.shortcuts, prefs.shortcuts);
        assert_eq!(reloaded.shortcuts.deafen, None, "effacé, pas remis");
    }

    /// F126 et F128 : un fichier d'une version précédente (case cochée ou
    /// non) ou réglé sur « Avancée » se relit sans erreur ; « Avancée » est
    /// gardée par un client qui la propose, « Standard » sinon.
    #[test]
    fn old_files_and_the_advanced_level_are_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(feature = "deepfilter")]
        let advanced = NoiseReduction::Advanced;
        #[cfg(not(feature = "deepfilter"))]
        let advanced = NoiseReduction::Standard;
        let cases = [
            (
                "{\"audio\":{\"noise_suppression\":\"on\"}}",
                NoiseReduction::Standard,
            ),
            (
                "{\"audio\":{\"noise_suppression\":\"off\"}}",
                NoiseReduction::Off,
            ),
            ("{\"audio\":{\"noise_reduction\":\"advanced\"}}", advanced),
        ];
        for (text, expected) in cases {
            std::fs::write(dir.path().join(AUDIO_FILE), text).unwrap();
            let prefs = AudioPrefs::load(dir.path()).unwrap();
            assert_eq!(prefs.audio.noise_reduction, expected, "{text}");
            assert_eq!(prefs.audio.activation, Activation::Voice);
        }
    }

    /// F126 et F99 : un fichier complet écrit par la V1.1 se relit en
    /// entier ; la case de réduction de bruit devient un niveau, le mode
    /// d'activation est l'activation vocale, aucune touche n'est choisie.
    #[test]
    fn a_complete_v1_1_file_is_taken_over() {
        let server = address("a.example.org");
        let v1_1 = format!(
            r#"{{
  "audio": {{
    "input": {{ "type": "device", "id": "CoreAudio:micro" }},
    "output": {{ "type": "system_default" }},
    "threshold": -42.0,
    "gain": 3.5,
    "noise_suppression": "off",
    "echo_cancellation": "on",
    "mute": "mic_muted",
    "cues": "off",
    "cue_volume": 70,
    "user_volumes": {{}}
  }},
  "volumes": {{ "{server}": {{ "3": 40 }} }}
}}"#
        );
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(AUDIO_FILE), v1_1).unwrap();
        let prefs = AudioPrefs::load(dir.path()).unwrap();
        let audio = &prefs.audio;
        assert_eq!(
            audio.input,
            crate::audio::DeviceChoice::Device("CoreAudio:micro".into())
        );
        assert_eq!(audio.output, crate::audio::DeviceChoice::SystemDefault);
        assert_eq!(audio.threshold.dbfs(), -42.0);
        assert_eq!(audio.gain.db(), 3.5);
        assert_eq!(audio.noise_reduction, NoiseReduction::Off);
        assert_eq!(audio.echo_cancellation, Toggle::On);
        assert_eq!(audio.mute, MuteState::MicMuted);
        assert_eq!(audio.cues, Toggle::Off);
        assert_eq!(audio.cue_volume.percent(), 70);
        assert_eq!(audio.activation, Activation::Voice);
        assert_eq!(prefs.push_to_talk, None);
        assert_eq!(prefs.volume(&server, UserId::new(3).unwrap()).percent(), 40);
    }
}
