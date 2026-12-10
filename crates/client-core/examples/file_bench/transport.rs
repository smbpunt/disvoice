//! T76 PROTOTYPE: client side of the file transfers, over a TLS connection
//! pinned to the server's certificate fingerprint (same rule as
//! `client-core::tls`, copied here because it is crate-private).
//!
//! Two tracks: `Hyper` (hyper 1.x client, `http1` only) and `Manual` (request
//! written by hand, response head read with `httparse`).

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature,
};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

/// Size of a read from the disk.
const CHUNK: usize = 256 * 1024;

/// Client implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientTrack {
    Hyper,
    Manual,
}

/// End of an upload.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// HTTP status received.
    Status(u16),
    /// Cancelled by the caller: connection dropped.
    Cancelled,
}

#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if hex::encode(Sha256::digest(end_entity.as_ref())) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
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

/// File transfers to one server, for one session token.
#[derive(Clone)]
pub struct FileClient {
    address: SocketAddr,
    connector: TlsConnector,
    token: String,
    track: ClientTrack,
}

impl FileClient {
    /// Client pinned to `fingerprint` (hexadecimal).
    pub fn new(
        address: SocketAddr,
        fingerprint: &str,
        token: &str,
        track: ClientTrack,
    ) -> Result<Self> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = Pinned {
            fingerprint: fingerprint.to_owned(),
            algorithms: provider.signature_verification_algorithms,
        };
        let config = rustls::ClientConfig::builder_with_provider(
            Arc::clone(&provider) as Arc<CryptoProvider>
        )
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
        Ok(Self {
            address,
            connector: TlsConnector::from(Arc::new(config)),
            token: token.to_owned(),
            track,
        })
    }

    /// Same client, another token.
    pub fn with_token(&self, token: &str) -> Self {
        Self {
            token: token.to_owned(),
            ..self.clone()
        }
    }

    /// New pinned TLS connection.
    pub async fn tls(&self) -> Result<TlsStream<TcpStream>> {
        let tcp = TcpStream::connect(self.address).await?;
        tcp.set_nodelay(true)?;
        // `DISVOICE_PROTO_LINGER0=1`: abortive close (RST) when the stream is
        // dropped, for the cancellation experiment.
        if std::env::var("DISVOICE_PROTO_LINGER0").is_ok() {
            #[allow(deprecated)]
            tcp.set_linger(Some(std::time::Duration::ZERO))?;
        }
        let name = ServerName::try_from("localhost")?;
        Ok(self.connector.connect(name, tcp).await?)
    }

    /// Uploads `path` to `/uploads/<id>`; `progress` counts the bytes read
    /// from the disk and handed to the connection; `cancel` set to `true`
    /// drops the connection.
    pub async fn upload(
        &self,
        id: u64,
        path: &Path,
        progress: Arc<AtomicU64>,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<Outcome> {
        let sending = async {
            match self.track {
                ClientTrack::Hyper => self.upload_hyper(id, path, progress).await,
                ClientTrack::Manual => self.upload_manual(id, path, &progress).await,
            }
        };
        tokio::select! {
            outcome = sending => outcome,
            _ = cancel.wait_for(|cancelled| *cancelled) => Ok(Outcome::Cancelled),
        }
    }

    /// Downloads `/files/<id>` into `destination`; returns the status, the
    /// length and the SHA-256 of what was written.
    pub async fn download(
        &self,
        id: u64,
        destination: &Path,
        progress: &AtomicU64,
    ) -> Result<(u16, u64, String)> {
        match self.track {
            ClientTrack::Hyper => self.download_hyper(id, destination, progress).await,
            ClientTrack::Manual => self.download_manual(id, destination, progress).await,
        }
    }

    async fn upload_hyper(
        &self,
        id: u64,
        path: &Path,
        progress: Arc<AtomicU64>,
    ) -> Result<Outcome> {
        use futures_util::stream;
        use http_body_util::{BodyExt, StreamBody};
        use hyper::body::{Bytes, Frame};

        let file = tokio::fs::File::open(path).await?;
        let length = file.metadata().await?.len();
        let chunks = stream::unfold(file, |mut file| async move {
            let mut buffer = vec![0; CHUNK];
            match file.read(&mut buffer).await {
                Ok(0) => None,
                Ok(read) => {
                    buffer.truncate(read);
                    Some((
                        Ok::<_, std::io::Error>(Frame::data(Bytes::from(buffer))),
                        file,
                    ))
                }
                Err(error) => Some((Err(error), file)),
            }
        });
        let counted = futures_util::StreamExt::map(chunks, move |frame| {
            if let Ok(frame) = &frame
                && let Some(data) = frame.data_ref()
            {
                progress.fetch_add(data.len() as u64, Ordering::Relaxed);
            }
            frame
        });
        let body = StreamBody::new(counted).boxed_unsync();
        let request = hyper::Request::put(format!("/uploads/{id}"))
            .header(hyper::header::HOST, "disvoice")
            .header(
                hyper::header::AUTHORIZATION,
                format!("Bearer {}", self.token),
            )
            .header(hyper::header::CONTENT_LENGTH, length)
            .body(body)?;
        let mut sender = self.hyper_sender().await?;
        let response = sender.0.send_request(request).await?;
        Ok(Outcome::Status(response.status().as_u16()))
    }

    async fn hyper_sender<B>(&self) -> Result<(hyper::client::conn::http1::SendRequest<B>, Abort)>
    where
        B: hyper::body::Body + Send + 'static,
        B::Data: Send,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let tls = self.tls().await?;
        let (sender, connection) =
            hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(tls)).await?;
        let task = tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok((sender, Abort(task)))
    }

    async fn download_hyper(
        &self,
        id: u64,
        destination: &Path,
        progress: &AtomicU64,
    ) -> Result<(u16, u64, String)> {
        use http_body_util::{BodyExt, Empty};
        use hyper::body::Bytes;

        let request = hyper::Request::get(format!("/files/{id}"))
            .header(hyper::header::HOST, "disvoice")
            .header(
                hyper::header::AUTHORIZATION,
                format!("Bearer {}", self.token),
            )
            .body(Empty::<Bytes>::new())?;
        let (mut sender, _abort) = self.hyper_sender().await?;
        let response = sender.send_request(request).await?;
        let status = response.status().as_u16();
        let mut body = response.into_body();
        let mut file = tokio::fs::File::create(destination).await?;
        let mut hasher = Sha256::new();
        let mut length = 0;
        while let Some(frame) = body.frame().await {
            if let Ok(data) = frame?.into_data() {
                hasher.update(&data);
                file.write_all(&data).await?;
                length += data.len() as u64;
                progress.fetch_add(data.len() as u64, Ordering::Relaxed);
            }
        }
        file.flush().await?;
        Ok((status, length, hex::encode(hasher.finalize())))
    }

    async fn upload_manual(&self, id: u64, path: &Path, progress: &AtomicU64) -> Result<Outcome> {
        let mut file = tokio::fs::File::open(path).await?;
        let length = file.metadata().await?.len();
        let mut tls = self.tls().await?;
        let head = format!(
            "PUT /uploads/{id} HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {}\r\n\
             Content-Length: {length}\r\nConnection: close\r\n\r\n",
            self.token
        );
        tls.write_all(head.as_bytes()).await?;
        let mut buffer = vec![0; CHUNK];
        loop {
            let read = file.read(&mut buffer).await?;
            if read == 0 {
                break;
            }
            tls.write_all(&buffer[..read]).await?;
            progress.fetch_add(read as u64, Ordering::Relaxed);
        }
        tls.flush().await?;
        let (status, _, _) = read_response_head(&mut tls).await?;
        Ok(Outcome::Status(status))
    }

    async fn download_manual(
        &self,
        id: u64,
        destination: &Path,
        progress: &AtomicU64,
    ) -> Result<(u16, u64, String)> {
        let mut tls = self.tls().await?;
        let head = format!(
            "GET /files/{id} HTTP/1.1\r\nHost: disvoice\r\nAuthorization: Bearer {}\r\n\
             Connection: close\r\n\r\n",
            self.token
        );
        tls.write_all(head.as_bytes()).await?;
        let (status, content_length, leftover) = read_response_head(&mut tls).await?;
        let mut file = tokio::fs::File::create(destination).await?;
        let mut hasher = Sha256::new();
        let expected = content_length.unwrap_or(0);
        let mut length = leftover.len() as u64;
        hasher.update(&leftover);
        file.write_all(&leftover).await?;
        let mut buffer = vec![0; CHUNK];
        while length < expected {
            let read = tls.read(&mut buffer).await?;
            if read == 0 {
                bail!("connection closed after {length} of {expected} bytes");
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read]).await?;
            length += read as u64;
            progress.fetch_add(read as u64, Ordering::Relaxed);
        }
        file.flush().await?;
        Ok((status, length, hex::encode(hasher.finalize())))
    }
}

/// Aborts the hyper connection task when dropped (cancellation).
pub struct Abort(tokio::task::JoinHandle<()>);

impl Drop for Abort {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Reads a response head: status, `Content-Length`, bytes read after it.
pub async fn read_response_head<S: tokio::io::AsyncRead + Unpin>(
    stream: &mut S,
) -> Result<(u16, Option<u64>, Vec<u8>)> {
    let mut buffer = vec![0; 16 * 1024];
    let mut filled = 0;
    loop {
        let read = stream.read(&mut buffer[filled..]).await?;
        if read == 0 {
            bail!("connection closed before the response");
        }
        filled += read;
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut response = httparse::Response::new(&mut headers);
        if let httparse::Status::Complete(length) = response.parse(&buffer[..filled])? {
            let status = response.code.context("status")?;
            let content_length = response
                .headers
                .iter()
                .find(|header| header.name.eq_ignore_ascii_case("content-length"))
                .and_then(|header| std::str::from_utf8(header.value).ok()?.parse().ok());
            return Ok((status, content_length, buffer[length..filled].to_vec()));
        }
        if filled == buffer.len() {
            bail!("response head too large");
        }
    }
}
