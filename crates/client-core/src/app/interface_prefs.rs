//! Réglages d'interface persistés (F161, F186) : thème et langue choisis,
//! et date de la dernière visite, qui ne sert qu'à la phrase du bonjour
//! (F167), gardés dans `interface.json` du dossier du client. Lecture
//! tolérante : une valeur inconnue vaut celle par défaut sans perdre
//! l'autre réglage.
//! Le thème appliqué et la langue affichée se déduisent du choix et du
//! système par des fonctions pures ([`ThemeChoice::resolve`],
//! [`LanguageChoice::resolve`](crate::i18n::LanguageChoice::resolve)).

use std::path::Path;

use disvoice_protocol::Timestamp;
use serde::{Deserialize, Serialize};

use super::audio_prefs::lenient;
use crate::files::{Visibility, write_atomic};
use crate::i18n::LanguageChoice;

/// Nom du fichier des réglages d'interface dans le dossier du client.
pub(crate) const INTERFACE_FILE: &str = "interface.json";

/// Apparence claire ou sombre : celle du système, ou celle appliquée au
/// client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Appearance {
    /// Clair.
    Light,
    /// Sombre.
    Dark,
}

/// Thème choisi dans les réglages (F161).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Celui du système, suivi quand il change (F162). Par défaut.
    #[default]
    System,
    /// Clair.
    Light,
    /// Sombre.
    Dark,
}

impl ThemeChoice {
    /// Tous les choix, dans l'ordre d'affichage.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Apparence appliquée pour ce choix et l'apparence du système.
    pub fn resolve(self, system: Appearance) -> Appearance {
        match self {
            Self::System => system,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }
}

/// Erreur de lecture ou d'écriture des réglages d'interface.
#[derive(Debug, thiserror::Error)]
pub(crate) enum InterfacePrefsError {
    /// Lecture ou écriture du fichier.
    #[error("fichier des réglages d'interface : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("réglages d'interface invalides : {0}")]
    Invalid(String),
}

/// Réglages d'interface de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct InterfacePrefs {
    /// Thème choisi ; illisible : « Système ».
    #[serde(deserialize_with = "lenient")]
    pub(crate) theme: ThemeChoice,
    /// Langue choisie ; illisible : « Système ».
    #[serde(deserialize_with = "lenient")]
    pub(crate) language: LanguageChoice,
    /// Dernière visite : lancement, puis fermeture (F167) ; illisible ou
    /// absente : aucune.
    #[serde(deserialize_with = "lenient")]
    pub(crate) last_visit: Option<Timestamp>,
}

impl InterfacePrefs {
    /// Relit les réglages du dossier : valeurs par défaut s'il n'y en a
    /// pas ; erreur si le fichier n'est pas un objet JSON (l'appelant prend
    /// alors les valeurs par défaut).
    pub(crate) fn load(dir: &Path) -> Result<Self, InterfacePrefsError> {
        let path = dir.join(INTERFACE_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|error| InterfacePrefsError::Invalid(error.to_string()))
    }

    /// Relit les réglages du dossier ; illisibles, ceux par défaut, sans
    /// bandeau : un choix d'apparence perdu se refait d'un clic.
    pub(crate) fn load_or_default(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|error| {
            tracing::warn!("{error} : réglages d'interface par défaut");
            Self::default()
        })
    }

    /// Enregistre les réglages dans le dossier.
    pub(crate) fn save(&self, dir: &Path) -> Result<(), InterfacePrefsError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| InterfacePrefsError::Invalid(error.to_string()))?;
        write_atomic(
            &dir.join(INTERFACE_FILE),
            text.as_bytes(),
            Visibility::Default,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_follows_the_choice_then_the_system() {
        use Appearance::{Dark, Light};
        assert_eq!(ThemeChoice::System.resolve(Light), Light);
        assert_eq!(ThemeChoice::System.resolve(Dark), Dark);
        assert_eq!(ThemeChoice::Light.resolve(Dark), Light);
        assert_eq!(ThemeChoice::Dark.resolve(Light), Dark);
    }

    /// F161, F186 : les choix sont gardés d'un lancement à l'autre.
    #[test]
    fn choices_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap(),
            InterfacePrefs::default(),
            "premier lancement : « Système » partout"
        );
        let chosen = InterfacePrefs {
            theme: ThemeChoice::Light,
            language: LanguageChoice::En,
            last_visit: Some(Timestamp(1_796_161_200_000)),
        };
        chosen.save(dir.path()).unwrap();
        assert_eq!(InterfacePrefs::load(dir.path()).unwrap(), chosen);
    }

    /// Une valeur inconnue ne fait perdre que ce réglage ; un fichier
    /// abîmé est signalé, et l'appelant repart des valeurs par défaut.
    #[test]
    fn a_damaged_file_is_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(INTERFACE_FILE);
        std::fs::write(
            &path,
            r#"{"theme":"violet","language":"en","last_visit":"hier","extra":1}"#,
        )
        .unwrap();
        let read = InterfacePrefs::load(dir.path()).unwrap();
        assert_eq!(read.theme, ThemeChoice::System);
        assert_eq!(read.language, LanguageChoice::En);
        assert_eq!(read.last_visit, None);
        std::fs::write(&path, "{ pas du json").unwrap();
        assert!(InterfacePrefs::load(dir.path()).is_err());
        assert_eq!(
            InterfacePrefs::load_or_default(dir.path()),
            InterfacePrefs::default()
        );
        std::fs::write(&path, r#"{"language":42}"#).unwrap();
        assert_eq!(
            InterfacePrefs::load(dir.path()).unwrap(),
            InterfacePrefs::default()
        );
    }
}
