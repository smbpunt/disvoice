//! Local identity: an Ed25519 key pair generated at first launch
//! (F02), exportable and re-importable (F03).

use std::path::{Path, PathBuf};

use disvoice_protocol::{Challenge, PublicKey, Signature, auth_payload};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};

use crate::files::{Visibility, write_atomic};
use crate::fingerprint::Fingerprint;

/// Name of the identity file in the client folder.
pub const IDENTITY_FILE: &str = "identity.json";

/// Version of the identity file format.
const FORMAT_VERSION: u32 = 1;

/// Identity handling error.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    /// Reading or writing the file.
    #[error("fichier d'identité : {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("fichier d'identité invalide : {0}")]
    Invalid(String),
    /// Random generator unavailable.
    #[error("générateur aléatoire indisponible : {0}")]
    Random(String),
    /// Another identity already exists in the folder.
    #[error("une autre identité existe déjà ({existing}) ; importer en mode remplacement")]
    AlreadyExists {
        /// Public key of the existing identity.
        existing: PublicKey,
    },
}

/// Where the loaded identity comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityOrigin {
    /// Generated just now (first launch).
    Created,
    /// Read back from the folder.
    Loaded,
}

/// Import behaviour when another identity already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Refuse the import.
    KeepExisting,
    /// Replace the existing identity.
    Replace,
}

/// The user's identity.
pub struct Identity {
    key: SigningKey,
}

#[derive(Serialize, Deserialize)]
struct IdentityFile {
    version: u32,
    secret_key: String,
}

impl Identity {
    /// Generates a new identity.
    pub fn generate() -> Result<Self, IdentityError> {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).map_err(|error| IdentityError::Random(error.to_string()))?;
        Ok(Self {
            key: SigningKey::from_bytes(&secret),
        })
    }

    /// Public key, which identifies the user on each server.
    pub fn public_key(&self) -> PublicKey {
        PublicKey::from_bytes(self.key.verifying_key().to_bytes())
    }

    /// Signs a server's authentication challenge, for the connection that
    /// showed this certificate and no other (F625).
    pub fn sign_challenge(&self, challenge: &Challenge, certificate: &Fingerprint) -> Signature {
        let payload = auth_payload(challenge, certificate.as_bytes());
        Signature::from_bytes(self.key.sign(&payload).to_bytes())
    }

    /// Loads the identity from the folder, or creates it at first launch (F02).
    pub fn load_or_create(dir: &Path) -> Result<(Self, IdentityOrigin), IdentityError> {
        let path = identity_path(dir);
        if path.exists() {
            return Ok((Self::read(&path)?, IdentityOrigin::Loaded));
        }
        let identity = Self::generate()?;
        identity.write(&path)?;
        Ok((identity, IdentityOrigin::Created))
    }

    /// Exports the identity to a file (F03). The file contains the secret
    /// key: keep it somewhere safe.
    pub fn export_to(&self, file: &Path) -> Result<(), IdentityError> {
        self.write(file)
    }

    /// Imports an exported identity into the client folder (F03).
    pub fn import(file: &Path, dir: &Path, mode: ImportMode) -> Result<Self, IdentityError> {
        let imported = Self::read(file)?;
        let path = identity_path(dir);
        if mode == ImportMode::KeepExisting && path.exists() {
            let existing = Self::read(&path)?.public_key();
            if existing != imported.public_key() {
                return Err(IdentityError::AlreadyExists { existing });
            }
        }
        imported.write(&path)?;
        Ok(imported)
    }

    fn read(path: &Path) -> Result<Self, IdentityError> {
        let text = std::fs::read_to_string(path)?;
        let file: IdentityFile = serde_json::from_str(&text)
            .map_err(|error| IdentityError::Invalid(error.to_string()))?;
        if file.version != FORMAT_VERSION {
            return Err(IdentityError::Invalid(format!(
                "version {} inconnue",
                file.version
            )));
        }
        let mut secret = [0u8; 32];
        hex::decode_to_slice(file.secret_key.trim(), &mut secret)
            .map_err(|_| IdentityError::Invalid("clé secrète illisible".into()))?;
        Ok(Self {
            key: SigningKey::from_bytes(&secret),
        })
    }

    fn write(&self, path: &Path) -> Result<(), IdentityError> {
        let file = IdentityFile {
            version: FORMAT_VERSION,
            secret_key: hex::encode(self.key.to_bytes()),
        };
        let text = serde_json::to_string_pretty(&file)
            .map_err(|error| IdentityError::Invalid(error.to_string()))?;
        write_atomic(path, text.as_bytes(), Visibility::Private)?;
        Ok(())
    }
}

impl std::fmt::Debug for Identity {
    /// Only shows the public key: the secret key never leaks into traces.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", self.public_key())
    }
}

fn identity_path(dir: &Path) -> PathBuf {
    dir.join(IDENTITY_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F02: generated at first launch, read back afterwards.
    #[test]
    fn created_once_then_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let (first, origin) = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(origin, IdentityOrigin::Created);
        let (second, origin) = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(origin, IdentityOrigin::Loaded);
        assert_eq!(first.public_key(), second.public_key());
    }

    /// F03: export then import into another folder.
    #[test]
    fn export_then_import_keeps_the_same_key() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let (identity, _) = Identity::load_or_create(source.path()).unwrap();
        let exported = source.path().join("sauvegarde.json");
        identity.export_to(&exported).unwrap();
        let imported =
            Identity::import(&exported, target.path(), ImportMode::KeepExisting).unwrap();
        assert_eq!(imported.public_key(), identity.public_key());
        let (reloaded, origin) = Identity::load_or_create(target.path()).unwrap();
        assert_eq!(origin, IdentityOrigin::Loaded);
        assert_eq!(reloaded.public_key(), identity.public_key());
    }

    #[test]
    fn import_refuses_to_overwrite_another_identity_unless_asked() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let exported = source.path().join("sauvegarde.json");
        Identity::generate().unwrap().export_to(&exported).unwrap();
        Identity::load_or_create(target.path()).unwrap();
        let refused = Identity::import(&exported, target.path(), ImportMode::KeepExisting);
        assert!(matches!(refused, Err(IdentityError::AlreadyExists { .. })));
        assert!(Identity::import(&exported, target.path(), ImportMode::Replace).is_ok());
    }

    #[test]
    fn invalid_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.json");
        std::fs::write(&file, "{\"version\":1,\"secret_key\":\"zz\"}").unwrap();
        assert!(matches!(
            Identity::import(&file, dir.path(), ImportMode::Replace),
            Err(IdentityError::Invalid(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn identity_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Identity::load_or_create(dir.path()).unwrap();
        let mode = std::fs::metadata(dir.path().join(IDENTITY_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn debug_hides_secret() {
        let identity = Identity::generate().unwrap();
        let secret = hex::encode(identity.key.to_bytes());
        assert!(!format!("{identity:?}").contains(&secret));
    }
}
