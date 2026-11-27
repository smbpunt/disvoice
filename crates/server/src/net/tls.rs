//! Certificat TLS auto-signé, généré au premier démarrage et conservé dans
//! le dossier de données. Les clients épinglent son empreinte.

use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest, Sha256};
use tokio_rustls::TlsAcceptor;

use crate::files::write_private;

const CERT_FILE: &str = "cert.pem";
const KEY_FILE: &str = "key.pem";

/// Erreur de préparation du TLS.
#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    /// Lecture ou écriture d'un fichier du dossier de données.
    #[error("fichier TLS : {0}")]
    Io(#[from] std::io::Error),
    /// Fichier PEM illisible.
    #[error("PEM invalide : {0}")]
    Pem(#[from] rustls::pki_types::pem::Error),
    /// Génération du certificat impossible.
    #[error("génération du certificat : {0}")]
    Generate(#[from] rcgen::Error),
    /// Configuration rustls refusée.
    #[error("configuration TLS : {0}")]
    Rustls(#[from] rustls::Error),
}

/// Certificat et clé du serveur.
pub(crate) struct TlsIdentity {
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

impl TlsIdentity {
    /// Charge le certificat du dossier de données, ou le génère s'il manque.
    pub(crate) fn load_or_create(data_dir: &Path) -> Result<Self, TlsError> {
        let cert_path = data_dir.join(CERT_FILE);
        let key_path = data_dir.join(KEY_FILE);
        if !cert_path.exists() || !key_path.exists() {
            let generated = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])?;
            write_private(&key_path, generated.signing_key.serialize_pem().as_bytes())?;
            std::fs::write(&cert_path, generated.cert.pem())?;
            tracing::info!(
                "certificat TLS auto-signé généré dans {}",
                data_dir.display()
            );
        }
        Ok(Self {
            certificate: CertificateDer::from_pem_file(&cert_path)?,
            key: PrivateKeyDer::from_pem_file(&key_path)?,
        })
    }

    /// Empreinte SHA-256 du certificat, en hexadécimal : celle que les
    /// clients épinglent.
    pub(crate) fn fingerprint(&self) -> String {
        hex::encode(Sha256::digest(self.certificate.as_ref()))
    }

    /// Accepteur TLS pour le WebSocket.
    pub(crate) fn acceptor(&self) -> Result<TlsAcceptor, TlsError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![self.certificate.clone()], self.key.clone_key())?;
        Ok(TlsAcceptor::from(Arc::new(config)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certificate_is_generated_once_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let first = TlsIdentity::load_or_create(dir.path()).unwrap();
        let second = TlsIdentity::load_or_create(dir.path()).unwrap();
        assert_eq!(first.fingerprint(), second.fingerprint());
        assert_eq!(first.fingerprint().len(), 64);
        assert!(first.acceptor().is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn private_key_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        TlsIdentity::load_or_create(dir.path()).unwrap();
        let mode = std::fs::metadata(dir.path().join(KEY_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
