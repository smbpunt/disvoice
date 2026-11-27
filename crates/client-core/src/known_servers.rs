//! Serveurs connus : empreinte du certificat épinglée à la première
//! connexion, comme SSH.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};
use crate::fingerprint::Fingerprint;

/// Nom du fichier des serveurs connus dans le dossier du client.
pub const KNOWN_SERVERS_FILE: &str = "known_servers.json";

/// Erreur de lecture ou d'écriture des serveurs connus.
#[derive(Debug, thiserror::Error)]
pub enum KnownServersError {
    /// Lecture ou écriture du fichier.
    #[error("fichier des serveurs connus : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("fichier des serveurs connus invalide : {0}")]
    Invalid(#[from] serde_json::Error),
}

/// Verdict sur le certificat présenté par un serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinCheck {
    /// Empreinte identique à celle épinglée.
    Trusted,
    /// Première connexion : l'empreinte sera épinglée.
    FirstUse,
    /// L'empreinte a changé : possible usurpation, la connexion est refusée.
    Mismatch {
        /// Empreinte épinglée.
        expected: Fingerprint,
        /// Empreinte présentée.
        presented: Fingerprint,
    },
}

/// Compare l'empreinte présentée à celle épinglée.
pub(crate) fn check_pin(pinned: Option<Fingerprint>, presented: Fingerprint) -> PinCheck {
    match pinned {
        None => PinCheck::FirstUse,
        Some(expected) if expected == presented => PinCheck::Trusted,
        Some(expected) => PinCheck::Mismatch {
            expected,
            presented,
        },
    }
}

/// Empreintes épinglées, par adresse de serveur.
#[derive(Debug, Clone)]
pub struct KnownServers {
    path: PathBuf,
    entries: BTreeMap<String, Fingerprint>,
}

impl KnownServers {
    /// Charge le fichier du dossier ; liste vide s'il n'existe pas.
    pub fn load(dir: &Path) -> Result<Self, KnownServersError> {
        let path = dir.join(KNOWN_SERVERS_FILE);
        let entries = if path.exists() {
            serde_json::from_str(&std::fs::read_to_string(&path)?)?
        } else {
            BTreeMap::new()
        };
        Ok(Self { path, entries })
    }

    /// Empreinte épinglée pour ce serveur.
    pub fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.entries.get(&address.to_string()).copied()
    }

    /// Épingle l'empreinte de ce serveur (en mémoire ; voir `save`).
    pub fn trust(&mut self, address: &ServerAddress, fingerprint: Fingerprint) {
        self.entries.insert(address.to_string(), fingerprint);
    }

    /// Oublie ce serveur : la prochaine connexion épinglera le nouveau
    /// certificat. Rend `true` s'il était connu.
    pub fn forget(&mut self, address: &ServerAddress) -> bool {
        self.entries.remove(&address.to_string()).is_some()
    }

    /// Écrit le fichier.
    pub fn save(&self) -> Result<(), KnownServersError> {
        let text = serde_json::to_string_pretty(&self.entries)?;
        write_atomic(&self.path, text.as_bytes(), Visibility::Default)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address() -> ServerAddress {
        "example.org:7443".parse().unwrap()
    }

    #[test]
    fn pin_verdicts() {
        let a = Fingerprint::of_certificate(b"a");
        let b = Fingerprint::of_certificate(b"b");
        assert_eq!(check_pin(None, a), PinCheck::FirstUse);
        assert_eq!(check_pin(Some(a), a), PinCheck::Trusted);
        assert_eq!(
            check_pin(Some(a), b),
            PinCheck::Mismatch {
                expected: a,
                presented: b
            }
        );
    }

    #[test]
    fn pins_survive_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let fingerprint = Fingerprint::of_certificate(b"a");
        let mut known = KnownServers::load(dir.path()).unwrap();
        assert_eq!(known.pinned(&address()), None);
        known.trust(&address(), fingerprint);
        known.save().unwrap();
        let mut reloaded = KnownServers::load(dir.path()).unwrap();
        assert_eq!(reloaded.pinned(&address()), Some(fingerprint));
        assert!(reloaded.forget(&address()));
        assert!(!reloaded.forget(&address()));
    }
}
