//! Self-signed TLS certificate, generated at first start and kept in
//! the data folder. Clients pin its fingerprint.

use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest, Sha256};
use tokio_rustls::TlsAcceptor;

use crate::files::write_private;

const CERT_FILE: &str = "cert.pem";
const KEY_FILE: &str = "key.pem";

/// TLS preparation error.
#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    /// Reading or writing a file of the data folder.
    #[error("TLS file: {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable PEM file.
    #[error("invalid PEM: {0}")]
    Pem(#[from] rustls::pki_types::pem::Error),
    /// Certificate generation impossible.
    #[error("certificate generation: {0}")]
    Generate(#[from] rcgen::Error),
    /// Rustls configuration refused.
    #[error("TLS configuration: {0}")]
    Rustls(#[from] rustls::Error),
}

/// Server certificate and key.
pub(crate) struct TlsIdentity {
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

impl TlsIdentity {
    /// Loads the certificate from the data folder, or generates it if missing.
    pub(crate) fn load_or_create(data_dir: &Path) -> Result<Self, TlsError> {
        let cert_path = data_dir.join(CERT_FILE);
        let key_path = data_dir.join(KEY_FILE);
        if !cert_path.exists() || !key_path.exists() {
            let generated = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])?;
            write_private(&key_path, generated.signing_key.serialize_pem().as_bytes())?;
            std::fs::write(&cert_path, generated.cert.pem())?;
            tracing::info!(
                "self-signed TLS certificate generated in {}",
                data_dir.display()
            );
        }
        Ok(Self {
            certificate: CertificateDer::from_pem_file(&cert_path)?,
            key: PrivateKeyDer::from_pem_file(&key_path)?,
        })
    }

    /// SHA-256 fingerprint of the certificate, in hexadecimal: the one clients
    /// pin.
    pub(crate) fn fingerprint(&self) -> String {
        hex::encode(self.digest())
    }

    /// The same fingerprint, in bytes: the one the music program signs.
    pub(crate) fn digest(&self) -> [u8; 32] {
        Sha256::digest(self.certificate.as_ref()).into()
    }

    /// TLS acceptor for the WebSocket.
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
