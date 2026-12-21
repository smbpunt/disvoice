//! Certificate authorities of the outbound connections (F426): those of
//! `webpki-roots` in production, a test authority in tests. Disvoice's own
//! certificate and its pinning play no part here.

use std::sync::Arc;

use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, RootCertStore};
use thiserror::Error;
use tokio_rustls::TlsConnector;

/// A certificate given as an authority is not one.
#[derive(Debug, Error)]
#[error("invalid certificate authority")]
pub struct AuthorityError;

/// Authorities against which a site's certificate is checked.
#[derive(Debug, Clone)]
pub struct Authorities(Arc<RootCertStore>);

impl Authorities {
    /// The authorities embedded in the server (`webpki-roots`).
    pub fn webpki() -> Self {
        Self(Arc::new(RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        }))
    }

    /// Authorities given in DER (tests).
    pub fn from_der<'a>(
        certificates: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self, AuthorityError> {
        let mut store = RootCertStore::empty();
        for certificate in certificates {
            store
                .add(CertificateDer::from(certificate.to_vec()))
                .map_err(|_| AuthorityError)?;
        }
        Ok(Self(Arc::new(store)))
    }

    /// TLS client over these authorities, with the `ring` provider and
    /// HTTP/1.1 only.
    pub(super) fn connector(&self) -> TlsConnector {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            // Proven invariant: the `ring` provider, with the `tls12`
            // feature of the workspace, supports TLS 1.2 and 1.3.
            .expect("the ring provider supports the default TLS versions");
        let mut config = builder
            .with_root_certificates(Arc::clone(&self.0))
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        TlsConnector::from(Arc::new(config))
    }
}
