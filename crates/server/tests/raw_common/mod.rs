//! Client WebSocket brut des tests : il envoie des trames que `client-core`
//! n'enverrait jamais (version périmée, signature fausse, JSON illisible),
//! pour vérifier les refus du serveur pendant et après la poignée de main.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::Identity;
use disvoice_protocol::{
    Challenge, ClientFrame, ClientMessage, Nickname, PROTOCOL_VERSION, RequestId, ServerMessage,
    Signature,
};
use futures_util::{SinkExt, StreamExt};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

/// Délai maximal d'attente d'une trame.
const RECEIVE_TIMEOUT: Duration = Duration::from_secs(15);

/// Ce que le serveur a envoyé, ou la fin de la connexion.
#[derive(Debug)]
pub enum Received {
    Message(Box<ServerMessage>),
    Closed,
}

/// Connexion brute, après `hello`.
pub struct Raw {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    pub challenge: Challenge,
}

impl Raw {
    /// Ouvre TCP, TLS (certificat accepté sans épinglage : seul le serveur
    /// de test répond) et WebSocket, puis lit `hello`.
    pub async fn open(server: SocketAddr) -> Self {
        let tcp = TcpStream::connect(server).await.expect("connexion TCP");
        let provider = rustls::crypto::ring::default_provider();
        let verifier = AnyCertificate(provider.signature_verification_algorithms);
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .expect("versions TLS")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        let name = ServerName::try_from(server.ip().to_string()).expect("nom TLS");
        let tls = TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .expect("poignée de main TLS");
        let url = format!("wss://{server}/");
        let (ws, _) = tokio_tungstenite::client_async(url, tls)
            .await
            .expect("ouverture du WebSocket");
        let mut raw = Self {
            ws,
            challenge: Challenge::from_bytes([0; 32]),
        };
        match raw.receive().await {
            Received::Message(message) => match *message {
                ServerMessage::Hello { challenge, .. } => raw.challenge = challenge,
                other => panic!("hello attendu, reçu {other:?}"),
            },
            Received::Closed => panic!("hello attendu, connexion fermée"),
        }
        raw
    }

    /// Envoie une requête numérotée.
    pub async fn send(&mut self, request_id: u32, message: ClientMessage) {
        let frame = ClientFrame {
            request_id: RequestId(request_id),
            message,
        };
        let text = serde_json::to_string(&frame).expect("trame sérialisée");
        self.send_raw(Message::text(text)).await;
    }

    /// Envoie une trame telle quelle.
    pub async fn send_raw(&mut self, message: Message) {
        self.ws.send(message).await.expect("envoi de la trame");
    }

    /// `auth` signé par `identity`, avec la version de protocole donnée.
    pub async fn auth(&mut self, identity: &Identity, nickname: &str, protocol_version: u32) {
        let signature = identity.sign_challenge(&self.challenge);
        self.auth_signed(identity, nickname, protocol_version, signature)
            .await;
    }

    /// `auth` avec une signature quelconque.
    pub async fn auth_signed(
        &mut self,
        identity: &Identity,
        nickname: &str,
        protocol_version: u32,
        signature: Signature,
    ) {
        let message = ClientMessage::Auth {
            protocol_version,
            public_key: identity.public_key(),
            nickname: Nickname::new(nickname).expect("pseudo valide"),
            password: None,
            signature,
        };
        self.send(1, message).await;
    }

    /// Authentifie `identity` et attend `welcome`.
    pub async fn log_in(&mut self, identity: &Identity, nickname: &str) {
        self.auth(identity, nickname, PROTOCOL_VERSION).await;
        match self.receive().await {
            Received::Message(message) if matches!(*message, ServerMessage::Welcome { .. }) => {}
            other => panic!("welcome attendu, reçu {other:?}"),
        }
    }

    /// Prochain message du serveur (les trames de contrôle sont ignorées).
    pub async fn receive(&mut self) -> Received {
        let waiting = async {
            loop {
                match self.ws.next().await {
                    None | Some(Err(_)) => return Received::Closed,
                    Some(Ok(Message::Close(_))) => return Received::Closed,
                    Some(Ok(Message::Text(text))) => {
                        let message = serde_json::from_str(text.as_str()).expect("trame serveur");
                        return Received::Message(Box::new(message));
                    }
                    Some(Ok(_)) => {}
                }
            }
        };
        tokio::time::timeout(RECEIVE_TIMEOUT, waiting)
            .await
            .expect("trame attendue dans le délai")
    }

    /// Attend l'erreur du serveur, en ignorant les diffusions.
    pub async fn error(&mut self) -> ServerMessage {
        loop {
            match self.receive().await {
                Received::Message(message) if matches!(*message, ServerMessage::Error { .. }) => {
                    return *message;
                }
                Received::Message(_) => {}
                Received::Closed => panic!("erreur attendue, connexion fermée"),
            }
        }
    }
}

/// Accepte tout certificat ; les signatures de la poignée de main restent
/// vérifiées.
#[derive(Debug)]
struct AnyCertificate(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.0)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.0)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}
