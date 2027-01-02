//! T119, T141, T153, T166, T197, T204, T237, T257, T267, T283: a client refuses a server
//! whose `hello` announces a version under its minimum, before sending anything, and no
//! other (F623). The server side is in `crates/server/tests/protocol_v18.rs`.

use std::path::Path;
use std::sync::Arc;

use disvoice_client_core::{
    ConnectError, ConnectRequest, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    Challenge, ErrorCode, Nickname, OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, ServerAccess,
    ServerMessage, ServerName,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

/// Refusal of a server that is full.
const FULL: &str = r#"{"type":"error","request_id":1,"error":{"code":"server_full"}}"#;

/// A real server: it writes the certificate the old server reuses.
async fn real_server(data: &Path) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"Ancien\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"),
    )
    .unwrap();
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .unwrap()
}

/// A server speaking this version: TLS with the real certificate, WebSocket,
/// `hello`, then the frames of the client are counted. The first one gets a
/// message of no version, then a refusal.
async fn server_of_version(
    data: &Path,
    protocol_version: u32,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<usize>) {
    let certificate = CertificateDer::from_pem_file(data.join("cert.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_file(data.join("key.pem")).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let serving = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let tls = acceptor.accept(tcp).await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tls).await.unwrap();
        let hello = ServerMessage::Hello {
            protocol_version,
            server_name: ServerName::new("Ancien").unwrap(),
            access: ServerAccess::Public,
            challenge: Challenge::from_bytes([5; 32]),
        };
        let text = serde_json::to_string(&hello).unwrap();
        ws.send(Message::text(text)).await.unwrap();
        // Frames of the client until it closes.
        let mut frames = 0;
        while let Some(Ok(message)) = ws.next().await {
            if matches!(message, Message::Text(_)) {
                frames += 1;
                for answer in [r#"{"type":"from_the_future","user_id":4}"#, FULL] {
                    ws.send(Message::text(answer)).await.unwrap();
                }
            }
        }
        frames
    });
    (address, serving)
}

/// What a client gets from a server of this version, and how many frames it
/// sent.
async fn attempt(data: &Path, protocol_version: u32) -> (Option<ConnectError>, usize) {
    let (address, serving) = server_of_version(data, protocol_version).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", address.port()).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    };
    let mut known = KnownServers::load(dir.path()).unwrap();
    let refused = connect(&request, &identity, &mut known).await.err();
    (refused, serving.await.unwrap())
}

#[tokio::test]
async fn a_server_under_the_minimum_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let real = real_server(data.path()).await;
    let outdated = OLDEST_PROTOCOL_VERSION - 1;
    let (refused, sent) = attempt(data.path(), outdated).await;
    assert!(
        matches!(refused, Some(ConnectError::UnsupportedVersion { server }) if server == outdated),
        "{refused:?}"
    );
    assert_eq!(sent, 0, "no `auth` sent to the old server");
    real.shutdown().await;
}

/// F623: a newer server gets the `auth`, and its answer counts; F622: what it
/// says before that the client does not know is ignored.
#[tokio::test]
async fn a_newer_server_decides_by_itself() {
    let data = tempfile::tempdir().unwrap();
    let real = real_server(data.path()).await;
    for version in [
        OLDEST_PROTOCOL_VERSION,
        PROTOCOL_VERSION,
        PROTOCOL_VERSION + 1,
    ] {
        let (refused, sent) = attempt(data.path(), version).await;
        assert!(
            matches!(refused, Some(ConnectError::Rejected(ErrorCode::ServerFull))),
            "{version}: {refused:?}"
        );
        assert_eq!(sent, 1, "{version}");
    }
    real.shutdown().await;
}
