//! Fake server: TLS with a certificate of its own, the WebSocket on
//! `/music`, and the messages of the protocol, sent and read by the test.

use std::sync::Arc;

use disvoice_protocol::companion::{
    CompanionAuth, CompanionHealth, CompanionVersion, FromCompanion, MusicBlock, ToCompanion,
    companion_auth_payload,
};
use disvoice_protocol::{COMPANION_PATH, Challenge, PROTOCOL_VERSION};
use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};

use super::soon;

pub struct FakeServer {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    certificate: [u8; 32],
}

/// Message of the program.
#[derive(Debug, PartialEq)]
pub enum Said {
    Text(FromCompanion),
    Block(MusicBlock),
}

/// One connection of the program.
pub struct Session {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    certificate: [u8; 32],
}

impl FakeServer {
    pub async fn start() -> Self {
        let made = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
        let der = made.cert.der().clone();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()));
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let certificate = Sha256::digest(&der).into();
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der], key)
            .unwrap();
        Self {
            listener: TcpListener::bind("127.0.0.1:0").await.unwrap(),
            acceptor: TlsAcceptor::from(Arc::new(config)),
            certificate,
        }
    }

    pub fn address(&self) -> String {
        self.listener.local_addr().unwrap().to_string()
    }

    /// Next connection, before `hello`.
    pub async fn connection(&self) -> Session {
        soon("a connection", async {
            let (tcp, _) = self.listener.accept().await.unwrap();
            let tls = self.acceptor.accept(tcp).await.unwrap();
            #[allow(clippy::result_large_err)]
            let path = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
                assert_eq!(request.uri().path(), COMPANION_PATH);
                Ok(response)
            };
            let ws = tokio_tungstenite::accept_hdr_async(tls, path)
                .await
                .unwrap();
            Session {
                ws,
                certificate: self.certificate,
            }
        })
        .await
    }

    /// Next connection, its key checked, accepted, and the state it
    /// announced.
    pub async fn accepted(&self) -> (Session, CompanionHealth) {
        let mut session = self.connection().await;
        session.check_key().await;
        session.send(&ToCompanion::Accepted).await;
        match session.receive().await {
            FromCompanion::Status(health) => (session, health),
            other => panic!("status expected: {other:?}"),
        }
    }
}

impl Session {
    pub async fn send(&mut self, message: &ToCompanion) {
        let text = serde_json::to_string(message).unwrap();
        self.send_raw(Message::text(text)).await;
    }

    pub async fn send_raw(&mut self, message: Message) {
        self.ws.send(message).await.unwrap();
    }

    /// Next message, which must be a text; `None`: the program closed the
    /// connection.
    pub async fn next(&mut self) -> Option<FromCompanion> {
        match self.said().await? {
            Said::Text(message) => Some(message),
            Said::Block(block) => panic!("unexpected: {block:?}"),
        }
    }

    /// Next message, of either kind.
    pub async fn said(&mut self) -> Option<Said> {
        soon("a message", async {
            loop {
                match self.ws.next().await {
                    Some(Ok(Message::Text(text))) => {
                        return Some(Said::Text(serde_json::from_str(&text).unwrap()));
                    }
                    Some(Ok(Message::Binary(bytes))) => {
                        return Some(Said::Block(MusicBlock::decode(&bytes).unwrap()));
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    Some(Ok(other)) => panic!("unexpected: {other:?}"),
                    Some(Err(_)) | None => return None,
                }
            }
        })
        .await
    }

    pub async fn receive(&mut self) -> FromCompanion {
        self.next().await.expect("closed by the program")
    }

    /// Sends a challenge and checks the answer like the real server will:
    /// with the fingerprint of its own certificate.
    pub async fn check_key(&mut self) -> CompanionAuth {
        self.check_key_as(PROTOCOL_VERSION).await
    }

    /// The same, by a server that speaks this version.
    pub async fn check_key_as(&mut self, protocol_version: u32) -> CompanionAuth {
        let challenge = Challenge::from_bytes([42; 32]);
        self.send(&ToCompanion::Hello {
            protocol_version,
            challenge,
        })
        .await;
        let FromCompanion::Auth(auth) = self.receive().await else {
            panic!("auth expected");
        };
        assert_eq!(auth.protocol_version, PROTOCOL_VERSION);
        assert_eq!(auth.version, version(env!("CARGO_PKG_VERSION")));
        let payload = companion_auth_payload(
            &challenge,
            &self.certificate,
            PROTOCOL_VERSION,
            &auth.version,
        );
        let signature = Signature::from_bytes(auth.signature.as_bytes());
        VerifyingKey::from_bytes(auth.public_key.as_bytes())
            .unwrap()
            .verify_strict(&payload, &signature)
            .unwrap();
        auth
    }
}

pub fn version(text: &str) -> CompanionVersion {
    CompanionVersion::new(text).unwrap()
}
