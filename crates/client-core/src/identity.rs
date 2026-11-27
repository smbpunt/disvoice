//! Identité locale : une paire de clés Ed25519 générée au premier lancement
//! (F02), exportable et réimportable (F03).

use std::path::{Path, PathBuf};

use disvoice_protocol::{Challenge, PublicKey, Signature, auth_payload};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};

use crate::files::{Visibility, write_atomic};

/// Nom du fichier d'identité dans le dossier du client.
pub const IDENTITY_FILE: &str = "identity.json";

/// Version du format de fichier d'identité.
const FORMAT_VERSION: u32 = 1;

/// Erreur de gestion de l'identité.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    /// Lecture ou écriture du fichier.
    #[error("fichier d'identité : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("fichier d'identité invalide : {0}")]
    Invalid(String),
    /// Générateur aléatoire indisponible.
    #[error("générateur aléatoire indisponible : {0}")]
    Random(String),
    /// Une autre identité existe déjà dans le dossier.
    #[error("une autre identité existe déjà ({existing}) ; importer en mode remplacement")]
    AlreadyExists {
        /// Clé publique de l'identité existante.
        existing: PublicKey,
    },
}

/// D'où vient l'identité chargée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityOrigin {
    /// Générée à l'instant (premier lancement).
    Created,
    /// Relue depuis le dossier.
    Loaded,
}

/// Comportement de l'import si une autre identité existe déjà.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Refuser l'import.
    KeepExisting,
    /// Remplacer l'identité existante.
    Replace,
}

/// Identité de l'utilisateur.
pub struct Identity {
    key: SigningKey,
}

#[derive(Serialize, Deserialize)]
struct IdentityFile {
    version: u32,
    secret_key: String,
}

impl Identity {
    /// Génère une nouvelle identité.
    pub fn generate() -> Result<Self, IdentityError> {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).map_err(|error| IdentityError::Random(error.to_string()))?;
        Ok(Self {
            key: SigningKey::from_bytes(&secret),
        })
    }

    /// Clé publique, qui identifie l'utilisateur sur chaque serveur.
    pub fn public_key(&self) -> PublicKey {
        PublicKey::from_bytes(self.key.verifying_key().to_bytes())
    }

    /// Signe le défi d'authentification d'un serveur.
    pub fn sign_challenge(&self, challenge: &Challenge) -> Signature {
        Signature::from_bytes(self.key.sign(&auth_payload(challenge)).to_bytes())
    }

    /// Charge l'identité du dossier, ou la crée au premier lancement (F02).
    pub fn load_or_create(dir: &Path) -> Result<(Self, IdentityOrigin), IdentityError> {
        let path = identity_path(dir);
        if path.exists() {
            return Ok((Self::read(&path)?, IdentityOrigin::Loaded));
        }
        let identity = Self::generate()?;
        identity.write(&path)?;
        Ok((identity, IdentityOrigin::Created))
    }

    /// Exporte l'identité dans un fichier (F03). Le fichier contient la clé
    /// secrète : à garder en lieu sûr.
    pub fn export_to(&self, file: &Path) -> Result<(), IdentityError> {
        self.write(file)
    }

    /// Importe une identité exportée dans le dossier du client (F03).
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
    /// N'affiche que la clé publique : la clé secrète ne sort jamais dans les traces.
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

    /// F02 : générée au premier lancement, relue ensuite.
    #[test]
    fn created_once_then_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let (first, origin) = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(origin, IdentityOrigin::Created);
        let (second, origin) = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(origin, IdentityOrigin::Loaded);
        assert_eq!(first.public_key(), second.public_key());
    }

    /// F03 : export puis import dans un autre dossier.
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
