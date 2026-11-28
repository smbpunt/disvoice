//! Révision d'un état : empreinte SHA-256 de sa forme canonique. Un TOML
//! lu avant un changement ne peut pas l'écraser sans le savoir.

use std::fmt;

use sha2::{Digest, Sha256};

use super::document::ConfigDocument;
use super::render::canonical;

/// Empreinte d'un document ; deux documents égaux ont la même.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConfigRevision([u8; 32]);

impl ConfigRevision {
    /// Révision d'un document.
    pub(crate) fn of(document: &ConfigDocument) -> Self {
        Self(Sha256::digest(canonical(document).as_bytes()).into())
    }

    /// Forme hexadécimale, en minuscules.
    pub(crate) fn to_hex(self) -> String {
        hex::encode(self.0)
    }
}

impl From<ConfigRevision> for disvoice_protocol::ConfigRevision {
    fn from(revision: ConfigRevision) -> Self {
        Self::from_bytes(revision.0)
    }
}

impl fmt::Display for ConfigRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}
