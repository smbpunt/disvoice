//! The real transport: `hyper` 1.x client (HTTP/1.1) over `tokio-rustls`,
//! pinned to the certificate of the session, as retained by the T76
//! prototype. The connection task is interrupted when its transfer is
//! dropped: cancelling is immediate and never depends on TCP. Every step
//! has a delay: the connection, the answer of a `GET`, the progress of a
//! `PUT` and of a download, so that a silent server never holds a place.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{AvatarId, MAX_AVATAR_BYTES, MAX_THUMBNAIL_BYTES};
use futures_util::future::{BoxFuture, FutureExt};
use futures_util::stream::{self, StreamExt};
use http_body_util::BodyExt;
use hyper::body::{Body, Bytes, Incoming as HyperIncoming};
use hyper::client::conn::http1::{self, SendRequest};
use hyper::header::{AUTHORIZATION, CONTENT_LENGTH, HOST};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;

use super::body::{ChangedFile, UploadBody, upload_body};
use super::{
    Content, FileTransport, Incoming, Progress, Remote, TransferError, UploadPart, photo_path,
};
use crate::servers::FileAccess;
use crate::tls::client_config;

/// Delay to open the connection (TCP and TLS).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Silence of the server beyond which a transfer is judged stalled (the
/// server itself cuts after 30 s without progress).
const STALL_TIMEOUT: Duration = Duration::from_secs(60);

/// Transfers over HTTP/1.1 to the server of the session.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HttpTransport {
    /// Silence after which a step is judged stalled.
    stall: Duration,
    /// Pause before each piece sent, to catch an upload in the middle.
    #[cfg(test)]
    pace: Duration,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self {
            stall: STALL_TIMEOUT,
            #[cfg(test)]
            pace: Duration::ZERO,
        }
    }
}

#[cfg(test)]
impl HttpTransport {
    /// Transport whose steps stall after `stall`, pausing `pace` before
    /// each piece it sends.
    pub(crate) fn for_tests(stall: Duration, pace: Duration) -> Self {
        Self { stall, pace }
    }
}

impl FileTransport for HttpTransport {
    fn upload(
        &self,
        access: FileAccess,
        part: UploadPart,
        content: Content,
        progress: Progress,
    ) -> BoxFuture<'static, Result<(), TransferError>> {
        let this = *self;
        async move {
            let length = content.len();
            let body = upload_body(content, progress.clone());
            #[cfg(test)]
            let body = super::body::paced(body, this.pace);
            let request = request(&access, hyper::Method::PUT, part.path())
                .header(CONTENT_LENGTH, length)
                .body(body)
                .map_err(TransferError::network)?;
            let (mut sender, _connection) = open::<UploadBody>(&access).await?;
            let sent = sender.send_request(request);
            let response = while_moving(this.stall, &progress, sent)
                .await?
                .map_err(upload_error)?;
            expect(&response, StatusCode::NO_CONTENT)
        }
        .boxed()
    }

    fn download(
        &self,
        access: FileAccess,
        remote: Remote,
        size: u64,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        let exact = remote.exact_size();
        get(access, remote.path(), self.stall, move |received| {
            if received == size || (!exact && received <= size) {
                Ok(received)
            } else {
                Err(size)
            }
        })
        .boxed()
    }

    fn thumbnail(
        &self,
        access: FileAccess,
        remote: Remote,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        get(access, remote.thumbnail_path(), self.stall, |received| {
            if received <= MAX_THUMBNAIL_BYTES {
                Ok(received)
            } else {
                Err(MAX_THUMBNAIL_BYTES)
            }
        })
        .boxed()
    }

    fn photo(
        &self,
        access: FileAccess,
        avatar: AvatarId,
    ) -> BoxFuture<'static, Result<Incoming, TransferError>> {
        get(access, photo_path(&avatar), self.stall, |received| {
            if received <= MAX_AVATAR_BYTES {
                Ok(received)
            } else {
                Err(MAX_AVATAR_BYTES)
            }
        })
        .boxed()
    }
}

/// `GET path`: its `Content-Length`, which `accept` turns into the length
/// to read or refuses (with the length expected), then its pieces.
async fn get(
    access: FileAccess,
    path: String,
    stall: Duration,
    accept: impl FnOnce(u64) -> Result<u64, u64>,
) -> Result<Incoming, TransferError> {
    let request = request(&access, hyper::Method::GET, path)
        .body(http_body_util::Empty::<Bytes>::new())
        .map_err(TransferError::network)?;
    let (mut sender, connection) = open(&access).await?;
    let response = tokio::time::timeout(stall, sender.send_request(request))
        .await
        .map_err(|_| stalled())?
        .map_err(TransferError::network)?;
    expect(&response, StatusCode::OK)?;
    let received = announced_length(&response)?;
    let length =
        accept(received).map_err(|expected| TransferError::Length { received, expected })?;
    Ok(Incoming {
        length,
        pieces: pieces(response.into_body(), connection, stall),
    })
}

/// Head of a request to the server of `access`: the token in
/// `Authorization`, never in the path.
fn request(
    access: &FileAccess,
    method: hyper::Method,
    path: String,
) -> hyper::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(path)
        .header(HOST, access.address.to_string())
        .header(AUTHORIZATION, format!("Bearer {}", access.token.encode()))
}

/// The expected status, or the server's refusal.
fn expect<B>(response: &Response<B>, wanted: StatusCode) -> Result<(), TransferError> {
    if response.status() == wanted {
        Ok(())
    } else {
        Err(TransferError::Refused(response.status()))
    }
}

/// `step`, as long as `progress` moves: stalled after `stall` without a
/// new byte (an upload whose body is sent waits at most `stall` for the
/// answer).
async fn while_moving<T>(
    stall: Duration,
    progress: &Progress,
    step: impl std::future::Future<Output = T>,
) -> Result<T, TransferError> {
    tokio::pin!(step);
    let mut seen = progress.get();
    loop {
        match tokio::time::timeout(stall, &mut step).await {
            Ok(done) => return Ok(done),
            Err(_) if progress.get() == seen => return Err(stalled()),
            Err(_) => seen = progress.get(),
        }
    }
}

fn stalled() -> TransferError {
    TransferError::Network("transfer stalled".to_owned())
}

/// Failure of an upload: a file changed since it was attached is told
/// apart.
fn upload_error(error: hyper::Error) -> TransferError {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(&error);
    while let Some(current) = cause {
        let changed = current
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .is_some_and(|inner| inner.is::<ChangedFile>());
        if changed {
            return TransferError::Changed;
        }
        cause = current.source();
    }
    TransferError::network(error)
}

/// `Content-Length` of a download, required.
fn announced_length<B>(response: &Response<B>) -> Result<u64, TransferError> {
    response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| TransferError::Network("download without a length".to_owned()))
}

/// Interrupts the connection task when dropped.
struct Connection(JoinHandle<()>);

impl Drop for Connection {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// New connection, pinned to the certificate of the session.
async fn open<B>(access: &FileAccess) -> Result<(SendRequest<B>, Connection), TransferError>
where
    B: Body + Send + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let (config, _) = client_config(Some(access.fingerprint)).map_err(TransferError::network)?;
    let host = access.address.host().to_owned();
    let name = ServerName::try_from(host.clone()).map_err(TransferError::network)?;
    let connecting = async {
        let tcp = crate::tcp::connect(&host, access.address.port()).await?;
        TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
    };
    let tls = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| TransferError::Network("connection timed out".to_owned()))?
        .map_err(TransferError::network)?;
    let (sender, connection) = http1::handshake(TokioIo::new(tls))
        .await
        .map_err(TransferError::network)?;
    let task = tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::debug!("file connection closed: {error}");
        }
    });
    Ok((sender, Connection(task)))
}

/// Data pieces of a download body; the connection lives as long as they
/// are read.
fn pieces(
    body: HyperIncoming,
    connection: Connection,
    stall: Duration,
) -> futures_util::stream::BoxStream<'static, Result<Bytes, TransferError>> {
    stream::try_unfold(
        (body, connection),
        move |(mut body, connection)| async move {
            loop {
                let frame = tokio::time::timeout(stall, body.frame())
                    .await
                    .map_err(|_| stalled())?;
                match frame {
                    None => return Ok(None),
                    Some(frame) => {
                        let frame = frame.map_err(TransferError::network)?;
                        if let Ok(data) = frame.into_data() {
                            return Ok(Some((data, (body, connection))));
                        }
                    }
                }
            }
        },
    )
    .boxed()
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
