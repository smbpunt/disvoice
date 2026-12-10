//! Known servers: certificate fingerprint pinned at the first
//! connection, like SSH.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};
use crate::fingerprint::Fingerprint;

/// Name of the known servers file in the client folder.
pub const KNOWN_SERVERS_FILE: &str = "known_servers.json";

/// Error reading or writing the known servers.
#[derive(Debug, thiserror::Error)]
pub enum KnownServersError {
    /// Reading or writing the file.
    #[error("fichier des serveurs connus : {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("fichier des serveurs connus invalide : {0}")]
    Invalid(#[from] serde_json::Error),
}

/// Verdict on the certificate presented by a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PinCheck {
    /// Fingerprint identical to the pinned one.
    Trusted,
    /// First connection: the fingerprint will be pinned.
    FirstUse,
    /// The fingerprint changed: possible impersonation, the connection is refused.
    Mismatch {
        /// Pinned fingerprint.
        expected: Fingerprint,
        /// Presented fingerprint.
        presented: Fingerprint,
    },
}

/// Compares the presented fingerprint with the pinned one.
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

/// Pinned fingerprints, by server address.
#[derive(Debug, Clone)]
pub struct KnownServers {
    path: PathBuf,
    entries: BTreeMap<String, Fingerprint>,
}

impl KnownServers {
    /// Loads the folder's file; empty list if it does not exist.
    pub fn load(dir: &Path) -> Result<Self, KnownServersError> {
        let path = dir.join(KNOWN_SERVERS_FILE);
        let entries = if path.exists() {
            serde_json::from_str(&std::fs::read_to_string(&path)?)?
        } else {
            BTreeMap::new()
        };
        Ok(Self { path, entries })
    }

    /// Pinned fingerprint for this server.
    pub fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.entries.get(&address.to_string()).copied()
    }

    /// Pins this server's fingerprint (in memory; see `save`).
    pub fn trust(&mut self, address: &ServerAddress, fingerprint: Fingerprint) {
        self.entries.insert(address.to_string(), fingerprint);
    }

    /// Forgets this server: the next connection will pin the new
    /// certificate. Returns `true` if it was known.
    pub fn forget(&mut self, address: &ServerAddress) -> bool {
        self.entries.remove(&address.to_string()).is_some()
    }

    /// Writes the file.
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
