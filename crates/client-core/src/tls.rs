//! TLS côté client : le certificat auto-signé du serveur est accepté sur la
//! foi de son empreinte épinglée, pas d'une autorité de certification.

use std::sync::{Arc, OnceLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, SignatureScheme};

use crate::fingerprint::Fingerprint;
use crate::known_servers::{PinCheck, check_pin};

/// Vérificateur qui compare l'empreinte du certificat à celle épinglée et
/// note l'empreinte présentée. Les signatures de la poignée de main restent
/// vérifiées : seul le détenteur de la clé du certificat peut se faire passer
/// pour le serveur.
#[derive(Debug)]
pub(crate) struct PinningVerifier {
    pinned: Option<Fingerprint>,
    presented: Arc<OnceLock<Fingerprint>>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinningVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let presented = Fingerprint::of_certificate(end_entity.as_ref());
        // Une seule poignée de main par vérificateur : la valeur est unique.
        let _ = self.presented.set(presented);
        match check_pin(self.pinned, presented) {
            PinCheck::Trusted | PinCheck::FirstUse => Ok(ServerCertVerified::assertion()),
            PinCheck::Mismatch { .. } => Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Configuration TLS pour une connexion, et la case où sera notée
/// l'empreinte présentée par le serveur.
pub(crate) fn client_config(
    pinned: Option<Fingerprint>,
) -> Result<(rustls::ClientConfig, Arc<OnceLock<Fingerprint>>), rustls::Error> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let presented = Arc::new(OnceLock::new());
    let verifier = PinningVerifier {
        pinned,
        presented: Arc::clone(&presented),
        algorithms: provider.signature_verification_algorithms,
    };
    let config =
        rustls::ClientConfig::builder_with_provider(Arc::clone(&provider) as Arc<CryptoProvider>)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
    Ok((config, presented))
}
