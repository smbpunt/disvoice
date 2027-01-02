//! A server of another protocol version, for the client, the bot and the MCP:
//! it says `hello` in this version, then gives the same answer to every frame.
//! It takes any number of connections.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;

use disvoice_client_core::Fingerprint;
use disvoice_protocol::{
    Challenge, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, ServerAccess, ServerMessage, ServerName,
};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;

/// Version of a server too old for this client, which stops at its `hello`.
pub const OLD: u32 = OLDEST_PROTOCOL_VERSION - 1;
/// Version of a server that takes no client as old as this one.
pub const NEW: u32 = PROTOCOL_VERSION + 1;

/// What a server of version [`NEW`] answers to the `auth` of this client.
pub fn too_old_for_it() -> String {
    let error = format!(r#"{{"code":"unsupported_version","server_version":{NEW}}}"#);
    format!(r#"{{"type":"error","request_id":1,"error":{error}}}"#)
}

/// The running server; it stops when dropped.
pub struct OtherVersion {
    pub address: SocketAddr,
    pub fingerprint: Fingerprint,
    /// Frames received on each connection, once it is over.
    received: mpsc::UnboundedReceiver<usize>,
    serving: JoinHandle<()>,
}

impl Drop for OtherVersion {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

impl OtherVersion {
    /// Starts a server of `version`, which gives `answers` to each frame.
    pub async fn start(version: u32, answers: &[&str]) -> Self {
        let signed = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let certificate = signed.cert.der().clone();
        let key = PrivateKeyDer::try_from(signed.signing_key.serialize_der()).unwrap();
        let fingerprint = Fingerprint::of_certificate(&certificate);
        let acceptor = acceptor(certificate, key);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let answers: Vec<String> = answers.iter().map(ToString::to_string).collect();
        let (over, received) = mpsc::unbounded_channel();
        let serving = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let talk = talk(acceptor.clone(), tcp, version, answers.clone());
                let over = over.clone();
                tokio::spawn(async move {
                    // The test may have read all it wanted.
                    let _ = over.send(talk.await);
                });
            }
        });
        Self {
            address,
            fingerprint,
            received,
            serving,
        }
    }

    /// Frames the next connection to end had sent.
    pub async fn frames(&mut self) -> usize {
        self.received.recv().await.unwrap()
    }
}

/// Accepts TLS with this certificate.
pub fn acceptor(certificate: CertificateDer<'static>, key: PrivateKeyDer<'static>) -> TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

/// One connection: `hello`, then the answers to each frame until the client
/// closes; returns how many frames it sent.
async fn talk(acceptor: TlsAcceptor, tcp: TcpStream, version: u32, answers: Vec<String>) -> usize {
    let tls = acceptor.accept(tcp).await.unwrap();
    let mut ws = tokio_tungstenite::accept_async(tls).await.unwrap();
    let hello = ServerMessage::Hello {
        protocol_version: version,
        server_name: ServerName::new("Ailleurs").unwrap(),
        access: ServerAccess::Public,
        challenge: Challenge::from_bytes([5; 32]),
    };
    let text = serde_json::to_string(&hello).unwrap();
    ws.send(Message::text(text)).await.unwrap();
    let mut frames = 0;
    while let Some(Ok(message)) = ws.next().await {
        if matches!(message, Message::Text(_)) {
            frames += 1;
            for answer in &answers {
                // The client may have closed after the first one.
                let _ = ws.send(Message::text(answer.clone())).await;
            }
        }
    }
    frames
}
