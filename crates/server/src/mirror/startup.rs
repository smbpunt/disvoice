//! Décision de démarrage, logique pure : d'après la base (vide ou non), le
//! fichier sur le disque et la dernière version synchronisée, que faire
//! avant d'écouter (F50, F52).

use crate::config::{
    ConfigDocument, DEFAULT_CONFIG, DocumentParts, LegacyFile, NetworkConfig, Problem, legacy,
    parse,
};
use crate::provisioning::InvalidConfig;

use super::sync::{FileChange, FileDecision, Mirror, Synced, change_from};

/// La base a-t-elle déjà été initialisée ?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Base {
    /// Base neuve.
    Empty,
    /// Base déjà en service.
    Existing,
}

/// Le fichier de configuration sur le disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnDisk {
    /// Pas de fichier.
    Absent,
    /// Son contenu.
    Present(String),
}

/// Ce que le démarrage doit faire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Startup {
    /// Base vide : créée depuis le fichier (le fichier par défaut, écrit
    /// d'abord, s'il manquait), puis identifiants écrits dans le fichier.
    Seed {
        /// Contenu du fichier, à appliquer à la base neuve.
        change: FileChange,
        /// Le fichier manquait : écrire d'abord le fichier par défaut.
        write_default: bool,
    },
    /// Base existante, fichier valide : ses changements depuis la dernière
    /// version synchronisée sont appliqués (`None` : aucun), puis le
    /// fichier est réécrit depuis l'état.
    Sync {
        /// Dernière version synchronisée.
        synced: Synced,
        /// Changements faits dans le fichier pendant l'arrêt.
        change: Option<FileChange>,
    },
    /// Base existante, fichier valide mais aucune version synchronisée
    /// connue : la base fait foi, le fichier est réécrit depuis l'état.
    Adopt(Synced),
    /// Base existante, fichier absent : écrit depuis la base.
    WriteFromBase(NetworkConfig),
    /// Base existante, fichier à l'ancien format : mis de côté, miroir neuf
    /// écrit depuis la base avec son réseau et ses admins.
    ReplaceLegacy(LegacyFile),
    /// Base existante, fichier invalide : laissé intact et signalé ; le
    /// serveur démarre sur la dernière version synchronisée.
    KeepInvalid {
        /// Dernière version synchronisée.
        synced: Synced,
        /// Raison du refus.
        error: InvalidConfig,
    },
}

/// Démarrage impossible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StartupError {
    /// Fichier V1 et base vide : il serait appliqué en supprimant tout ce
    /// qu'il ne décrit pas ; on ne devine pas.
    #[error(
        "le fichier de configuration est à l'ancien format (sans « config_version = 2 ») et \
         la base est vide : écrire un fichier au format version 2 (supprimer le fichier pour \
         partir du fichier par défaut, entièrement commenté)"
    )]
    LegacyOnEmptyBase,
    /// Fichier invalide et base vide.
    #[error("fichier de configuration invalide : {0}")]
    InvalidOnEmptyBase(InvalidConfig),
    /// Fichier invalide, et aucune version synchronisée pour démarrer.
    #[error(
        "fichier de configuration invalide, et aucune version synchronisée dans le dossier de \
         données pour démarrer quand même : {0}"
    )]
    InvalidWithoutSynced(InvalidConfig),
    /// Le fichier par défaut intégré est invalide : défaut du programme.
    #[error("fichier par défaut invalide : {0}")]
    DefaultFile(InvalidConfig),
}

/// Contenu du fichier, classé.
enum Content {
    Current(Synced),
    Legacy(LegacyFile),
    Invalid(InvalidConfig),
}

fn classify(text: String) -> Content {
    match parse(&text) {
        Ok(document) => Content::Current(Synced { text, document }),
        Err(error) if error.problem == Problem::MissingVersion => match legacy(&text) {
            Ok(file) => Content::Legacy(file),
            Err(error) => Content::Invalid(error.into()),
        },
        Err(error) => Content::Invalid(error.into()),
    }
}

/// Décide du démarrage.
pub(crate) fn decide(
    base: Base,
    file: OnDisk,
    synced: Option<Synced>,
) -> Result<Startup, StartupError> {
    match base {
        Base::Empty => seed(file),
        Base::Existing => resume(file, synced),
    }
}

/// Base vide : la dernière version synchronisée est la base vide, et tout
/// le fichier est à appliquer.
fn seed(file: OnDisk) -> Result<Startup, StartupError> {
    let (text, write_default) = match file {
        OnDisk::Absent => (DEFAULT_CONFIG.to_owned(), true),
        OnDisk::Present(text) => (text, false),
    };
    let target = match classify(text) {
        Content::Current(target) => target,
        Content::Legacy(_) => return Err(StartupError::LegacyOnEmptyBase),
        Content::Invalid(error) if write_default => return Err(StartupError::DefaultFile(error)),
        Content::Invalid(error) => return Err(StartupError::InvalidOnEmptyBase(error)),
    };
    let change = empty_like(&target.document)
        .and_then(|empty| change_from(&empty, &target.text))
        .map_err(StartupError::InvalidOnEmptyBase)?;
    Ok(Startup::Seed {
        change,
        write_default,
    })
}

/// État d'une base neuve qui porterait les réglages et le réseau du
/// fichier : ni admin, ni bannissement, ni canal. Un identifiant du fichier
/// y est donc inconnu.
fn empty_like(document: &ConfigDocument) -> Result<ConfigDocument, InvalidConfig> {
    let parts = DocumentParts {
        settings: document.settings().clone(),
        network: document.network().clone(),
        admins: Vec::new(),
        bans: Vec::new(),
        channels: Vec::new(),
        categories: Vec::new(),
    };
    ConfigDocument::new(parts).map_err(|error| InvalidConfig {
        line: None,
        message: error.to_string(),
    })
}

/// Base existante.
fn resume(file: OnDisk, synced: Option<Synced>) -> Result<Startup, StartupError> {
    let text = match file {
        OnDisk::Absent => {
            let network = match synced {
                Some(synced) => synced.network().clone(),
                None => default_network()?,
            };
            return Ok(Startup::WriteFromBase(network));
        }
        OnDisk::Present(text) => text,
    };
    match (classify(text), synced) {
        (Content::Legacy(file), _) => Ok(Startup::ReplaceLegacy(file)),
        (Content::Current(file), None) => Ok(Startup::Adopt(file)),
        (Content::Invalid(error), None) => Err(StartupError::InvalidWithoutSynced(error)),
        (Content::Invalid(error), Some(synced)) => Ok(Startup::KeepInvalid { synced, error }),
        (Content::Current(file), Some(synced)) => {
            let mirror = Mirror::new(synced.clone());
            match mirror.on_file(&file.text) {
                FileDecision::Ignore => Ok(Startup::Sync {
                    synced,
                    change: None,
                }),
                FileDecision::Apply(change) => Ok(Startup::Sync {
                    synced,
                    change: Some(change),
                }),
                FileDecision::Reject(error) => Ok(Startup::KeepInvalid { synced, error }),
            }
        }
    }
}

/// Réseau du fichier par défaut.
fn default_network() -> Result<NetworkConfig, StartupError> {
    Synced::read(DEFAULT_CONFIG.to_owned())
        .map(|synced| synced.network().clone())
        .map_err(StartupError::DefaultFile)
}

#[cfg(test)]
mod tests;
