//! Raw WebSocket client of the tests: it sends frames that `client-core`
//! would never send (outdated version, wrong signature, unreadable JSON),
//! to verify the server refusals during and after the handshake.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::{Fingerprint, Identity};
use disvoice_protocol::{
    AuthRequest, Challenge, ClientFrame, ClientMessage, ErrorCode, Nickname, PROTOCOL_VERSION,
    RequestId, ServerMessage, Signature, Status,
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

/// Maximum wait time for a frame.
const RECEIVE_TIMEOUT: Duration = Duration::from_secs(15);

/// What the server sent, or the end of the connection.
#[derive(Debug)]
pub enum Received {
    Message(Box<ServerMessage>),
    Closed,
}

/// Raw connection, after `hello`.
pub struct Raw {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    pub challenge: Challenge,
    /// Certificate that the server showed.
    pub certificate: Fingerprint,
}

impl Raw {
    /// Opens TCP, TLS (certificate accepted without pinning: only the test
    /// server answers) and WebSocket, then reads `hello`.
    pub async fn open(server: SocketAddr) -> Self {
        let tls = tls(server).await;
        let shown = tls.get_ref().1.peer_certificates().expect("certificate");
        let certificate = Fingerprint::of_certificate(&shown[0]);
        let url = format!("wss://{server}/");
        let (ws, _) = tokio_tungstenite::client_async(url, tls)
            .await
            .expect("WebSocket opening");
        let mut raw = Self {
            ws,
            challenge: Challenge::from_bytes([0; 32]),
            certificate,
        };
        match raw.receive().await {
            Received::Message(message) => match *message {
                ServerMessage::Hello { challenge, .. } => raw.challenge = challenge,
                other => panic!("hello expected, got {other:?}"),
            },
            Received::Closed => panic!("hello expected, connection closed"),
        }
        raw
    }

    /// Sends a numbered request.
    pub async fn send(&mut self, request_id: u32, message: ClientMessage) {
        let frame = ClientFrame {
            request_id: RequestId(request_id),
            message,
        };
        let text = serde_json::to_string(&frame).expect("frame serialized");
        self.send_raw(Message::text(text)).await;
    }

    /// Sends a frame as is.
    pub async fn send_raw(&mut self, message: Message) {
        self.ws.send(message).await.expect("frame sending");
    }

    /// `auth` signed by `identity`, with the given protocol version.
    pub async fn auth(&mut self, identity: &Identity, nickname: &str, protocol_version: u32) {
        let signature = identity.sign_challenge(&self.challenge, &self.certificate);
        self.auth_signed(identity, nickname, protocol_version, signature)
            .await;
    }

    /// `auth` with any signature.
    pub async fn auth_signed(
        &mut self,
        identity: &Identity,
        nickname: &str,
        protocol_version: u32,
        signature: Signature,
    ) {
        let message = ClientMessage::Auth(AuthRequest {
            protocol_version,
            public_key: identity.public_key(),
            nickname: Nickname::new(nickname).expect("valid nickname"),
            password: None,
            signature,
            status: Status::Online,
        });
        self.send(1, message).await;
    }

    /// `auth` of the current version, signed by `identity`, opening the
    /// session with `status` (F287).
    pub async fn auth_as(&mut self, identity: &Identity, nickname: &str, status: Status) {
        let message = ClientMessage::Auth(AuthRequest {
            protocol_version: PROTOCOL_VERSION,
            public_key: identity.public_key(),
            nickname: Nickname::new(nickname).expect("valid nickname"),
            password: None,
            signature: identity.sign_challenge(&self.challenge, &self.certificate),
            status,
        });
        self.send(1, message).await;
    }

    /// Authenticates `identity` and waits for `welcome`.
    pub async fn log_in(&mut self, identity: &Identity, nickname: &str) {
        self.auth(identity, nickname, PROTOCOL_VERSION).await;
        match self.receive().await {
            Received::Message(message) if matches!(*message, ServerMessage::Welcome { .. }) => {}
            other => panic!("welcome expected, got {other:?}"),
        }
    }

    /// Next message of the server (control frames are ignored).
    pub async fn receive(&mut self) -> Received {
        match self.receive_frame().await {
            Some(text) => {
                let message = serde_json::from_str(&text).expect("server frame");
                Received::Message(Box::new(message))
            }
            None => Received::Closed,
        }
    }

    /// Next text frame of the server, as sent; `None`: connection closed.
    pub async fn receive_frame(&mut self) -> Option<String> {
        let waiting = async {
            loop {
                match self.ws.next().await {
                    None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return None,
                    Some(Ok(Message::Text(text))) => return Some(text.as_str().to_owned()),
                    Some(Ok(_)) => {}
                }
            }
        };
        tokio::time::timeout(RECEIVE_TIMEOUT, waiting)
            .await
            .expect("frame expected within the delay")
    }

    /// Sends a request written by hand, its fields without the braces nor the
    /// number: why it is refused, by its number (F624).
    pub async fn refusal(&mut self, fields: &str) -> ErrorCode {
        const NUMBER: RequestId = RequestId(900);
        let frame = format!(r#"{{"request_id":{},{fields}}}"#, NUMBER.0);
        self.send_raw(Message::text(frame)).await;
        let ServerMessage::Error { request_id, error } = self.error().await else {
            unreachable!()
        };
        assert_eq!(request_id, Some(NUMBER), "{fields:.90}");
        error
    }

    /// Waits for the server error, ignoring broadcasts.
    pub async fn error(&mut self) -> ServerMessage {
        loop {
            match self.receive().await {
                Received::Message(message) if matches!(*message, ServerMessage::Error { .. }) => {
                    return *message;
                }
                Received::Message(_) => {}
                Received::Closed => panic!("error expected, connection closed"),
            }
        }
    }
}

/// Opens TCP and TLS to the test server, certificate accepted without
/// pinning: only the test server answers.
pub async fn tls(server: SocketAddr) -> TlsStream<TcpStream> {
    let tcp = TcpStream::connect(server).await.expect("TCP connection");
    // Without it, a small request may wait for the delayed ack of Linux.
    tcp.set_nodelay(true).expect("TCP_NODELAY");
    let provider = rustls::crypto::ring::default_provider();
    let verifier = AnyCertificate(provider.signature_verification_algorithms);
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let name = ServerName::try_from(server.ip().to_string()).expect("TLS name");
    TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .expect("TLS handshake")
}

/// Accepts any certificate; the handshake signatures stay
/// verified.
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
