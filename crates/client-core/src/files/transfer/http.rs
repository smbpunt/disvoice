//! The real transport: `hyper` 1.x client (HTTP/1.1) over `tokio-rustls`,
//! pinned to the certificate of the session, as retained by the T76
//! prototype. The connection task is interrupted when its transfer is
//! dropped: cancelling is immediate and never depends on TCP. The reads
//! share a few connections (see [`Reserve`]); an upload has its own. Every step
//! has a delay: the connection, the answer of a `GET`, the progress of a
//! `PUT` and of a download, so that a silent server never holds a place.

use std::time::Duration;

use disvoice_protocol::{AvatarId, MAX_AVATAR_BYTES, MAX_THUMBNAIL_BYTES};
use futures_util::future::{BoxFuture, FutureExt};
use futures_util::stream::{self, StreamExt};
use http_body_util::{BodyExt, Empty};
use hyper::body::{Bytes, Incoming as HyperIncoming};
use hyper::header::{AUTHORIZATION, CONTENT_LENGTH, HOST};
use hyper::{Request, Response, StatusCode};

use super::body::{ChangedFile, UploadBody, upload_body};
use super::connect::open;
use super::reserve::{ReadLine, Reserve};
use super::{
    Content, FileTransport, Incoming, Progress, Remote, TransferError, UploadPart, photo_path,
};
use crate::servers::FileAccess;

/// Silence of the server beyond which a transfer is judged stalled (the
/// server itself cuts after 30 s without progress).
const STALL_TIMEOUT: Duration = Duration::from_secs(60);

/// Transfers over HTTP/1.1 to the server of the session.
#[derive(Clone)]
pub(crate) struct HttpTransport {
    reserve: Reserve,
    /// Silence after which a step is judged stalled.
    stall: Duration,
    /// Pause before each piece sent, to catch an upload in the middle.
    #[cfg(test)]
    pace: Duration,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self {
            reserve: Reserve::default(),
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
        Self {
            reserve: Reserve::default(),
            stall,
            pace,
        }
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
        let stall = self.stall;
        #[cfg(test)]
        let pace = self.pace;
        async move {
            let length = content.len();
            let body = upload_body(content, progress.clone());
            #[cfg(test)]
            let body = super::body::paced(body, pace);
            let request = request(&access, hyper::Method::PUT, part.path())
                .header(CONTENT_LENGTH, length)
                .body(body)
                .map_err(TransferError::network)?;
            let mut line = open::<UploadBody>(&access).await?;
            let sent = line.sender.send_request(request);
            let response = while_moving(stall, &progress, sent)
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
        self.get(access, remote.path(), move |received| {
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
        self.get(access, remote.thumbnail_path(), |received| {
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
        self.get(access, photo_path(&avatar), |received| {
            if received <= MAX_AVATAR_BYTES {
                Ok(received)
            } else {
                Err(MAX_AVATAR_BYTES)
            }
        })
        .boxed()
    }
}

impl HttpTransport {
    /// `GET path`: its `Content-Length`, which `accept` turns into the length
    /// to read or refuses (with the length expected), then its pieces.
    fn get(
        &self,
        access: FileAccess,
        path: String,
        accept: impl FnOnce(u64) -> Result<u64, u64> + Send + 'static,
    ) -> impl Future<Output = Result<Incoming, TransferError>> + Send + 'static {
        let (reserve, stall) = (self.reserve.clone(), self.stall);
        async move {
            let (response, line) = answer(&reserve, &access, &path, stall).await?;
            expect(&response, StatusCode::OK)?;
            let received = announced_length(&response)?;
            let length = accept(received)
                .map_err(|expected| TransferError::Length { received, expected })?;
            Ok(Incoming {
                length,
                pieces: pieces(response.into_body(), (reserve, access, line), stall),
            })
        }
    }
}

/// The answer to `GET path`, on a connection kept if there is one: found
/// closed, the read is asked once more, on a new one. So is a read that
/// left too soon after another was cancelled, whose place the server had
/// not freed yet (`503`): opening a connection takes longer.
async fn answer(
    reserve: &Reserve,
    access: &FileAccess,
    path: &str,
    stall: Duration,
) -> Result<(Response<HyperIncoming>, ReadLine), TransferError> {
    if let Some(mut line) = reserve.take(access) {
        match ask(&mut line, access, path, stall).await? {
            Ok(response) if response.status() == StatusCode::SERVICE_UNAVAILABLE => {}
            Ok(response) => return Ok((response, line)),
            Err(error) => tracing::debug!("file connection no longer open: {error}"),
        }
    }
    let mut line = open(access).await?;
    let response = ask(&mut line, access, path, stall).await?;
    Ok((response.map_err(TransferError::network)?, line))
}

/// Sends `GET path` on `line`. The inner error is that of a connection
/// that gave no answer; a silent server is an outer one, never asked again.
async fn ask(
    line: &mut ReadLine,
    access: &FileAccess,
    path: &str,
    stall: Duration,
) -> Result<hyper::Result<Response<HyperIncoming>>, TransferError> {
    let request = request(access, hyper::Method::GET, path.to_owned())
        .body(Empty::new())
        .map_err(TransferError::network)?;
    let asking = async {
        line.sender.ready().await?;
        line.sender.send_request(request).await
    };
    tokio::time::timeout(stall, asking)
        .await
        .map_err(|_| stalled())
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

/// Data pieces of a download body. Its connection lives as long as they are
/// read, and goes back to the reserve once they all are.
fn pieces(
    body: HyperIncoming,
    connection: (Reserve, FileAccess, ReadLine),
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
                    None => {
                        let (reserve, access, line) = connection;
                        reserve.keep(&access, line);
                        return Ok(None);
                    }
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
