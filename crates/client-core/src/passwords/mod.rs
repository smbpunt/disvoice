//! Mots de passe des serveurs gardés par le client (F130 à F133).
//!
//! Un mot de passe accepté par le serveur est gardé dans `passwords.json`,
//! lisible par le seul propriétaire comme la clé d'identité, à côté de
//! `servers.json` qui n'en contient aucun. Le gestionnaire de serveurs le
//! joint à chaque connexion ; il l'efface quand le serveur le refuse, quand
//! le serveur devient public et quand le serveur est retiré.
//!
//! Les règles (quoi garder, quoi effacer) sont dans [`SavedPasswords::apply`],
//! sans disque ; la lecture et l'écriture du fichier sont des appels
//! bloquants, à faire hors des tâches Tokio.

// Seule l'application graphique (feature `share`) garde les mots de passe :
// sans elle, ce module ne sert pas.
#![cfg_attr(not(feature = "share"), allow(dead_code))]

use std::fmt;
use std::path::{Path, PathBuf};

use disvoice_protocol::{ServerAccess, ServerPassword};
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Nom du fichier des mots de passe dans le dossier du client.
pub(crate) const PASSWORD_FILE: &str = "passwords.json";

/// Version du format du fichier.
const FORMAT_VERSION: u32 = 1;

/// Erreur de lecture ou d'écriture des mots de passe. Ne contient jamais
/// de mot de passe : un contenu illisible n'est décrit que par sa position.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PasswordsError {
    /// Lecture ou écriture du fichier.
    #[error("mots de passe gardés : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("mots de passe gardés illisibles : {0}")]
    Invalid(String),
}

/// Ce qui arrive au mot de passe d'un serveur.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordEvent<'a> {
    /// Connexion acceptée (`welcome`) : l'instantané dit l'accès du serveur,
    /// `sent` est le mot de passe envoyé.
    Welcomed {
        access: ServerAccess,
        sent: Option<&'a ServerPassword>,
    },
    /// Le serveur a refusé la connexion faute du bon mot de passe
    /// (`wrong_password`, `password_required`).
    Refused,
    /// Le serveur a changé d'accès (`server_access_changed`).
    AccessChanged(ServerAccess),
    /// `set_server_password` de ce client accepté : nouveau mot de passe,
    /// ou `None` pour un serveur devenu public (F133).
    Changed(Option<&'a ServerPassword>),
    /// Le serveur est retiré de la liste.
    Removed,
}

/// Effet d'un événement sur le mot de passe gardé.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect<'a> {
    Keep(&'a ServerPassword),
    Forget,
    Nothing,
}

/// Règle de F130 à F133 : un mot de passe accepté est gardé, un refusé ou
/// devenu inutile est effacé.
fn effect(event: PasswordEvent<'_>) -> Effect<'_> {
    match event {
        PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            ..
        }
        | PasswordEvent::Refused
        | PasswordEvent::AccessChanged(ServerAccess::Public)
        | PasswordEvent::Changed(None)
        | PasswordEvent::Removed => Effect::Forget,
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            sent: Some(password),
        }
        | PasswordEvent::Changed(Some(password)) => Effect::Keep(password),
        // Accepté sans mot de passe sur un serveur protégé : rien à garder.
        // Protégé par un autre admin : l'ancien sera refusé, puis effacé.
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            sent: None,
        }
        | PasswordEvent::AccessChanged(ServerAccess::PasswordProtected) => Effect::Nothing,
    }
}

/// Nouveau mot de passe à envoyer aux prochaines connexions, si
/// l'événement le change : rien après un refus ou quand le serveur est
/// public (F131, F132), celui changé par ce client (F133).
pub(crate) fn next_sent(event: PasswordEvent<'_>) -> Option<Option<ServerPassword>> {
    match event {
        PasswordEvent::Refused
        | PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            ..
        }
        | PasswordEvent::AccessChanged(ServerAccess::Public) => Some(None),
        PasswordEvent::Changed(password) => Some(password.cloned()),
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            ..
        }
        | PasswordEvent::AccessChanged(ServerAccess::PasswordProtected)
        | PasswordEvent::Removed => None,
    }
}

/// Mots de passe gardés, par adresse de serveur, et le dossier de leur
/// fichier. Son `Debug` ne montre que les adresses.
#[derive(Clone)]
pub(crate) struct SavedPasswords {
    dir: PathBuf,
    entries: Vec<(ServerAddress, ServerPassword)>,
}

#[derive(Serialize, Deserialize)]
struct PasswordsFile {
    version: u32,
    servers: Vec<EntryFile>,
}

#[derive(Serialize, Deserialize)]
struct EntryFile {
    address: String,
    password: ServerPassword,
}

impl SavedPasswords {
    /// Aucun mot de passe gardé, fichier dans `dir`.
    pub(crate) fn empty(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            entries: Vec::new(),
        }
    }

    /// Mot de passe gardé pour ce serveur.
    pub(crate) fn get(&self, address: &ServerAddress) -> Option<&ServerPassword> {
        self.entries
            .iter()
            .find(|(known, _)| known == address)
            .map(|(_, password)| password)
    }

    /// Applique un événement ; `true` si le fichier est à réécrire.
    pub(crate) fn apply(&mut self, address: &ServerAddress, event: PasswordEvent<'_>) -> bool {
        match effect(event) {
            Effect::Keep(password) => self.keep(address, password),
            Effect::Forget => self.forget(address),
            Effect::Nothing => false,
        }
    }

    fn keep(&mut self, address: &ServerAddress, password: &ServerPassword) -> bool {
        match self.entries.iter_mut().find(|(known, _)| known == address) {
            Some((_, kept)) if kept == password => false,
            Some((_, kept)) => {
                *kept = password.clone();
                true
            }
            None => {
                self.entries.push((address.clone(), password.clone()));
                true
            }
        }
    }

    fn forget(&mut self, address: &ServerAddress) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(known, _)| known != address);
        self.entries.len() != before
    }

    fn to_json(&self) -> Result<String, PasswordsError> {
        let file = PasswordsFile {
            version: FORMAT_VERSION,
            servers: self
                .entries
                .iter()
                .map(|(address, password)| EntryFile {
                    address: address.to_string(),
                    password: password.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).map_err(|error| invalid(&error))
    }

    /// Relit le texte du fichier ; adresses et mots de passe sont revalidés.
    fn from_json(dir: &Path, text: &str) -> Result<Self, PasswordsError> {
        let file: PasswordsFile = serde_json::from_str(text).map_err(|error| invalid(&error))?;
        if file.version != FORMAT_VERSION {
            return Err(PasswordsError::Invalid(format!(
                "version {} inconnue",
                file.version
            )));
        }
        let mut saved = Self::empty(dir);
        for entry in file.servers {
            let address: ServerAddress = entry
                .address
                .parse()
                .map_err(|error| PasswordsError::Invalid(format!("{error}")))?;
            saved.keep(&address, &entry.password);
        }
        Ok(saved)
    }

    /// Charge les mots de passe du dossier du client ; aucun si le fichier
    /// n'existe pas. Appel bloquant.
    pub(crate) fn load(dir: &Path) -> Result<Self, PasswordsError> {
        let path = dir.join(PASSWORD_FILE);
        if !path.exists() {
            return Ok(Self::empty(dir));
        }
        Self::from_json(dir, &std::fs::read_to_string(path)?)
    }

    /// Écrit le fichier, lisible par le seul propriétaire. Appel bloquant.
    pub(crate) fn save(&self) -> Result<(), PasswordsError> {
        let text = self.to_json()?;
        write_atomic(
            &self.dir.join(PASSWORD_FILE),
            text.as_bytes(),
            Visibility::Private,
        )?;
        Ok(())
    }
}

/// Erreur JSON décrite par sa seule position : le message de `serde_json`
/// pourrait citer le contenu.
fn invalid(error: &serde_json::Error) -> PasswordsError {
    PasswordsError::Invalid(format!(
        "ligne {}, colonne {}",
        error.line(),
        error.column()
    ))
}

impl fmt::Debug for SavedPasswords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let addresses: Vec<String> = self
            .entries
            .iter()
            .map(|(address, _)| address.to_string())
            .collect();
        f.debug_struct("SavedPasswords")
            .field("dir", &self.dir)
            .field("servers", &addresses)
            .finish()
    }
}

#[cfg(test)]
mod tests;
