//! Revision of a state: SHA-256 fingerprint of its canonical form. A TOML
//! read before a change cannot overwrite it without knowing.

use std::fmt;

use sha2::{Digest, Sha256};

use super::document::ConfigDocument;
use super::render::canonical;

/// Fingerprint of a document; two equal documents have the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConfigRevision([u8; 32]);

impl ConfigRevision {
    /// Revision of a document.
    pub(crate) fn of(document: &ConfigDocument) -> Self {
        Self(Sha256::digest(canonical(document).as_bytes()).into())
    }

    /// Hexadecimal form, in lowercase.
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
