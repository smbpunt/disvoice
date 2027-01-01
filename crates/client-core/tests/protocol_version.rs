//! T119, T141, T153, T166, T197, T204, T237, T257, T267: a version 17 client refuses a server
//! that announces the previous version in its `hello`, before sending anything. The server
//! side (an older client refused by the server) is in
//! `crates/server/tests/protocol_v17.rs`.

use std::path::Path;
use std::sync::Arc;

use disvoice_client_core::{
    ConnectError, ConnectRequest, Identity, KnownServers, ServerAddress, connect,
};
use disvoice_protocol::{
    Challenge, Nickname, PROTOCOL_VERSION, ServerAccess, ServerMessage, ServerName,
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

/// A server speaking version 16: TLS with the real certificate, WebSocket,
/// `hello` with version 16, then whatever the client sends is kept.
async fn version_sixteen_server(
    data: &Path,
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
            protocol_version: 16,
            server_name: ServerName::new("Ancien").unwrap(),
            access: ServerAccess::Public,
            challenge: Challenge::from_bytes([5; 32]),
        };
        let text = serde_json::to_string(&hello).unwrap();
        ws.send(Message::text(text)).await.unwrap();
        // Frames of the client until it closes: it must send none.
        let mut frames = 0;
        while let Some(Ok(message)) = ws.next().await {
            if matches!(message, Message::Text(_)) {
                frames += 1;
            }
        }
        frames
    });
    (address, serving)
}

#[tokio::test]
async fn a_version_sixteen_server_is_refused() {
    assert_eq!(PROTOCOL_VERSION, 17);
    let data = tempfile::tempdir().unwrap();
    let real = real_server(data.path()).await;
    let (address, serving) = version_sixteen_server(data.path()).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", address.port()).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    };
    let mut known = KnownServers::load(dir.path()).unwrap();
    let refused = connect(&request, &identity, &mut known).await.err();
    assert!(
        matches!(
            refused,
            Some(ConnectError::UnsupportedVersion { server: 16 })
        ),
        "{refused:?}"
    );
    assert_eq!(
        serving.await.unwrap(),
        0,
        "no `auth` sent to the old server"
    );
    real.shutdown().await;
}
