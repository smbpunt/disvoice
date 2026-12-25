//! `HttpTransport` against a real server (pinned certificate) and against
//! a scripted TLS server that lies or keeps silent.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{FileId, FileToken, PreviewPictureId, UploadId};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::*;
use crate::address::ServerAddress;
use crate::files::transfer::{Content, Progress, Remote, UploadPart, save};
use crate::fingerprint::Fingerprint;
use crate::servers::FileAccess;
use crate::servers::files::SessionHold;

#[path = "reuse_tests.rs"]
mod reuse;

/// Bounds every test: a step without a delay would hang here.
const WAIT: Duration = Duration::from_secs(10);

/// A real server, whose certificate the scripted servers reuse.
async fn real_server(data: &Path) -> RunningServer {
    let config = Config::from_toml(
        "name = \"Fichiers\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
    )
    .unwrap();
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .unwrap()
}

fn access(address: SocketAddr, fingerprint: Fingerprint, hold: &SessionHold) -> FileAccess {
    FileAccess {
        address: ServerAddress::new("127.0.0.1", address.port()).unwrap(),
        fingerprint,
        token: FileToken::from_bytes([7; 32]),
        life: hold.life(),
    }
}

/// What a scripted server does once its TLS connection is open.
#[derive(Clone, Copy)]
enum Script {
    /// Reads the request and never answers.
    Silent,
    /// Answers `200` with this `Content-Length` and these bytes, then
    /// closes.
    Answer(u64, &'static [u8]),
}

/// TLS with the real server's certificate.
fn acceptor(data: &Path) -> TlsAcceptor {
    let certificate = CertificateDer::from_pem_file(data.join("cert.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_file(data.join("key.pem")).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

/// A TLS server with the real server's certificate, playing `script` on
/// each connection.
async fn scripted(data: &Path, script: Script) -> SocketAddr {
    let acceptor = acceptor(data);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut request = [0; 4096];
                let _ = tls.read(&mut request).await;
                match script {
                    Script::Silent => {
                        // Holds the connection open, without a word.
                        let _ = tls.read(&mut request).await;
                        tokio::time::sleep(WAIT * 2).await;
                    }
                    Script::Answer(length, body) => {
                        let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {length}\r\n\r\n");
                        let _ = tls.write_all(head.as_bytes()).await;
                        let _ = tls.write_all(body).await;
                        let _ = tls.shutdown().await;
                    }
                }
            });
        }
    });
    address
}

/// The real server and its pinned certificate.
async fn pinned(data: &Path) -> (RunningServer, Fingerprint) {
    let server = real_server(data).await;
    let fingerprint = server.certificate_fingerprint().parse().unwrap();
    (server, fingerprint)
}

fn transport() -> HttpTransport {
    HttpTransport::for_tests(Duration::from_millis(300), Duration::ZERO)
}

/// Downloads `size` bytes from `address`, then writes them.
async fn fetch(
    at: FileAccess,
    size: u64,
    folder: &Path,
) -> Result<super::super::Saved, TransferError> {
    let incoming = transport()
        .download(at, Remote::File(FileId::new(1).unwrap()), size)
        .await?;
    save(
        folder.to_path_buf(),
        "a.bin".into(),
        incoming,
        Progress::default(),
    )
    .await
}

#[tokio::test]
async fn a_certificate_other_than_the_pinned_one_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let hold = SessionHold::new();
    let other = Fingerprint::of_certificate(b"another server");
    let refused = transport()
        .download(
            access(server.local_addr(), other, &hold),
            Remote::File(FileId::new(1).unwrap()),
            1,
        )
        .await;
    assert!(
        matches!(refused, Err(TransferError::Network(_))),
        "{:?}",
        refused.err()
    );
    // The right certificate reaches the server, which refuses the token.
    let reached = transport()
        .download(
            access(server.local_addr(), fingerprint, &hold),
            Remote::File(FileId::new(1).unwrap()),
            1,
        )
        .await;
    let status = match reached {
        Err(TransferError::Refused(status)) => status,
        other => panic!("{:?}", other.err()),
    };
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    server.shutdown().await;
}

#[tokio::test]
async fn a_silent_server_stalls_the_download_and_the_upload() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let silent = scripted(data.path(), Script::Silent).await;
    let hold = SessionHold::new();
    let at = access(silent, fingerprint, &hold);
    let download = transport().download(at.clone(), Remote::File(FileId::new(1).unwrap()), 1);
    let failed = tokio::time::timeout(WAIT, download).await.unwrap();
    assert!(
        matches!(failed, Err(TransferError::Network(_))),
        "{:?}",
        failed.err()
    );
    let part = UploadPart::File(UploadId::new(1).unwrap());
    let content = Content::Memory(vec![1; 1000].into());
    let upload = transport().upload(at, part, content, Progress::default());
    let failed = tokio::time::timeout(WAIT, upload).await.unwrap();
    assert!(
        matches!(failed, Err(TransferError::Network(_))),
        "{failed:?}"
    );
    server.shutdown().await;
}

#[tokio::test]
async fn a_content_length_other_than_the_attachment_is_refused_before_writing() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let lying = scripted(data.path(), Script::Answer(2000, &[0; 2000])).await;
    let folder = tempfile::tempdir().unwrap();
    let hold = SessionHold::new();
    let error = fetch(access(lying, fingerprint, &hold), 1000, folder.path())
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            TransferError::Length {
                received: 2000,
                expected: 1000
            }
        ),
        "{error}"
    );
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    server.shutdown().await;
}

#[tokio::test]
async fn a_body_shorter_than_announced_fails_and_leaves_nothing() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let short = scripted(data.path(), Script::Answer(1000, &[0; 10])).await;
    let folder = tempfile::tempdir().unwrap();
    let hold = SessionHold::new();
    let error = fetch(access(short, fingerprint, &hold), 1000, folder.path())
        .await
        .unwrap_err();
    assert!(matches!(error, TransferError::Network(_)), "{error}");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    server.shutdown().await;
}

/// A body longer than its `Content-Length`: the bytes beyond are never
/// read, the file has exactly the attachment's size.
#[tokio::test]
async fn a_body_longer_than_announced_is_cut_at_the_attachment_size() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let long = scripted(data.path(), Script::Answer(10, &[1; 5000])).await;
    let folder = tempfile::tempdir().unwrap();
    let hold = SessionHold::new();
    let saved = fetch(access(long, fingerprint, &hold), 10, folder.path())
        .await
        .unwrap();
    let written = std::fs::read(folder.path().join(saved.name)).unwrap();
    assert_eq!(written, [1; 10]);
    server.shutdown().await;
}

/// A thumbnail announced beyond `MAX_THUMBNAIL_BYTES` is refused on its
/// `Content-Length`, before its body is read.
#[tokio::test]
async fn a_thumbnail_announced_too_large_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let announced = MAX_THUMBNAIL_BYTES + 1;
    let large = scripted(data.path(), Script::Answer(announced, &[0; 16])).await;
    let hold = SessionHold::new();
    let error = transport()
        .thumbnail(
            access(large, fingerprint, &hold),
            Remote::File(FileId::new(1).unwrap()),
        )
        .await
        .err()
        .unwrap();
    assert!(
        matches!(
            error,
            TransferError::Length { received, expected }
                if received == announced && expected == MAX_THUMBNAIL_BYTES
        ),
        "{error}"
    );
    server.shutdown().await;
}

/// A picture of a preview announces no size (F388): a body up to the most
/// it may weigh is taken; beyond, it is refused on its `Content-Length`,
/// before its body is read (F427).
#[tokio::test]
async fn a_preview_picture_is_bounded_not_exact() {
    let data = tempfile::tempdir().unwrap();
    let (server, fingerprint) = pinned(data.path()).await;
    let picture = || Remote::Preview(PreviewPictureId::new("p1").unwrap());
    let small = scripted(data.path(), Script::Answer(6, b"pixels")).await;
    let hold = SessionHold::new();
    let incoming = transport()
        .download(access(small, fingerprint, &hold), picture(), 1024)
        .await
        .unwrap();
    assert_eq!(incoming.length, 6);
    let large = scripted(data.path(), Script::Answer(2048, &[0; 16])).await;
    let error = transport()
        .download(access(large, fingerprint, &hold), picture(), 1024)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(
            error,
            TransferError::Length {
                received: 2048,
                expected: 1024
            }
        ),
        "{error}"
    );
    server.shutdown().await;
}
