//! T76 PROTOTYPE, track B: the request head is read with `httparse`, a
//! WebSocket upgrade is handed to `tokio-tungstenite` with the bytes already
//! read replayed, and a minimal HTTP/1.1 is written by hand. One request per
//! connection (`Connection: close`).

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};

use super::files::{OpenError, Upload, open_file};
use super::{
    Admission, BadToken, BoxedIo, CHUNK, Grant, MAX_HEAD_BYTES, Refusal, Routed, Settings, Target,
    authorize, target,
};

/// Headers kept from a request head.
struct Head {
    method: String,
    path: String,
    websocket: bool,
    content_length: Result<Option<u64>, ()>,
    chunked: bool,
    authorization: Option<Vec<u8>>,
}

enum HeadError {
    TooLarge,
    Malformed,
    Closed,
}

/// Reads until the end of the head; returns the bytes read (head and any
/// body bytes after it) and the head length.
async fn read_head(io: &mut BoxedIo) -> Result<(Vec<u8>, usize), HeadError> {
    let mut buffer = vec![0; MAX_HEAD_BYTES];
    let mut filled = 0;
    loop {
        if filled == buffer.len() {
            return Err(HeadError::TooLarge);
        }
        let read = io
            .read(&mut buffer[filled..])
            .await
            .map_err(|_| HeadError::Closed)?;
        if read == 0 {
            return Err(HeadError::Closed);
        }
        filled += read;
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut request = httparse::Request::new(&mut headers);
        match request.parse(&buffer[..filled]) {
            Ok(httparse::Status::Complete(length)) => {
                buffer.truncate(filled);
                return Ok((buffer, length));
            }
            Ok(httparse::Status::Partial) => {}
            Err(httparse::Error::TooManyHeaders) => return Err(HeadError::TooLarge),
            Err(_) => return Err(HeadError::Malformed),
        }
    }
}

fn has_token(value: &[u8], token: &str) -> bool {
    value
        .split(|b| *b == b',')
        .any(|part| part.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
}

fn parse_head(bytes: &[u8]) -> Option<Head> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut request = httparse::Request::new(&mut headers);
    request.parse(bytes).ok()?;
    if request.version != Some(1) {
        return None;
    }
    let (mut upgrade, mut connection_upgrade, mut content_length, mut chunked) =
        (false, false, Ok(None), false);
    let mut authorization = None;
    for header in request.headers.iter() {
        let name = header.name;
        if name.eq_ignore_ascii_case("upgrade") {
            upgrade |= has_token(header.value, "websocket");
        } else if name.eq_ignore_ascii_case("connection") {
            connection_upgrade |= has_token(header.value, "upgrade");
        } else if name.eq_ignore_ascii_case("content-length") {
            let parsed = std::str::from_utf8(header.value)
                .ok()
                .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|text| text.parse::<u64>().ok());
            content_length = match (content_length, parsed) {
                (Ok(None), Some(length)) => Ok(Some(length)),
                // Repeated or unreadable: refused.
                _ => Err(()),
            };
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = true;
        } else if name.eq_ignore_ascii_case("authorization") {
            authorization = Some(header.value.to_vec());
        }
    }
    Some(Head {
        method: request.method?.to_owned(),
        path: request.path?.to_owned(),
        websocket: upgrade && connection_upgrade,
        content_length,
        chunked,
        authorization,
    })
}

/// Routes one connection.
pub(super) async fn route(
    mut io: BoxedIo,
    settings: Arc<Settings>,
    admission: Admission,
    on_bad_token: BadToken,
) -> Routed {
    let read = tokio::time::timeout(settings.header_timeout, read_head(&mut io)).await;
    let (bytes, head_length) = match read {
        Ok(Ok(read)) => read,
        Ok(Err(HeadError::TooLarge)) => return refuse(io, Refusal::HeadTooLarge).await,
        Ok(Err(HeadError::Malformed)) => return refuse(io, Refusal::BadRequest).await,
        Ok(Err(HeadError::Closed)) | Err(_) => return Routed::Http,
    };
    let Some(head) = parse_head(&bytes[..head_length]) else {
        return refuse(io, Refusal::BadRequest).await;
    };
    if head.websocket {
        // tungstenite reads the head again from the replayed bytes.
        let replay: BoxedIo = Box::new(Rewind {
            prefix: bytes,
            position: 0,
            inner: io,
        });
        let accepting =
            tokio_tungstenite::accept_async_with_config(replay, Some(settings.ws_config));
        return match tokio::time::timeout(settings.header_timeout, accepting).await {
            Ok(Ok(ws)) => Routed::WebSocket(ws),
            _ => Routed::Http,
        };
    }
    if admission == Admission::Blocked {
        return refuse(io, Refusal::TooManyRequests).await;
    }
    let leftover = bytes[head_length..].to_vec();
    match serve(&mut io, &settings, &head, leftover, &on_bad_token).await {
        Ok(()) => {
            let _ = io.shutdown().await;
            Routed::Http
        }
        Err(Some(refusal)) => refuse(io, refusal).await,
        Err(None) => Routed::Http,
    }
}

/// Serves one file request. `Err(None)`: close without an answer.
async fn serve(
    io: &mut BoxedIo,
    settings: &Settings,
    head: &Head,
    leftover: Vec<u8>,
    on_bad_token: &BadToken,
) -> Result<(), Option<Refusal>> {
    let route = target(&head.method, &head.path)?;
    let grant = authorize(settings, head.authorization.as_deref(), on_bad_token)?;
    match route {
        Target::Upload(id) => upload(io, settings, head, leftover, grant, id).await,
        Target::File(id) => download(io, settings, grant, id).await,
    }
}

async fn upload(
    io: &mut BoxedIo,
    settings: &Settings,
    head: &Head,
    leftover: Vec<u8>,
    mut grant: Grant,
    id: u64,
) -> Result<(), Option<Refusal>> {
    let length = match (head.content_length, head.chunked) {
        (Err(()), _) | (Ok(Some(_)), true) => return Err(Some(Refusal::BadRequest)),
        (Ok(None), _) => return Err(Some(Refusal::LengthRequired)),
        (Ok(Some(length)), false) => length,
    };
    let expected = settings
        .announced(id)
        .await
        .ok_or(Some(Refusal::NotFound))?;
    if length != expected {
        return Err(Some(Refusal::PayloadTooLarge));
    }
    let mut upload = match Upload::create(settings, id, expected).await {
        Ok(upload) => upload,
        Err(OpenError::Exists) => return Err(Some(Refusal::Conflict)),
        Err(OpenError::Io(_)) => return Err(None),
    };
    // Bytes after the announced length (a pipelined request) are ignored:
    // one request per connection.
    let first = leftover
        .len()
        .min(usize::try_from(expected).unwrap_or(usize::MAX));
    upload.write(&leftover[..first]).await.map_err(|_| None)?;
    let mut buffer = vec![0; super::CHUNK];
    while upload.received < expected {
        let wanted = usize::try_from(expected - upload.received)
            .unwrap_or(usize::MAX)
            .min(buffer.len());
        let read = tokio::select! {
            read = tokio::time::timeout(settings.body_timeout, io.read(&mut buffer[..wanted])) => read,
            _ = grant.closed.changed() => return Err(None),
        };
        match read {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => return Err(None),
            Ok(Ok(read)) => upload.write(&buffer[..read]).await.map_err(|_| None)?,
        }
    }
    upload.finish().await.map_err(|_| None)?;
    io.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
        .await
        .map_err(|_| None)
}

async fn download(
    io: &mut BoxedIo,
    settings: &Settings,
    grant: Grant,
    id: u64,
) -> Result<(), Option<Refusal>> {
    let (mut file, length) = open_file(settings, id)
        .await
        .ok_or(Some(Refusal::NotFound))?;
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nContent-Type: application/octet-stream\r\n\
         Content-Disposition: attachment\r\nX-Content-Type-Options: nosniff\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    io.write_all(head.as_bytes()).await.map_err(|_| None)?;
    let mut buffer = vec![0; CHUNK];
    loop {
        if grant.closed.has_changed().is_err() {
            return Err(None);
        }
        let read = file.read(&mut buffer).await.map_err(|_| None)?;
        if read == 0 {
            return io.flush().await.map_err(|_| None);
        }
        io.write_all(&buffer[..read]).await.map_err(|_| None)?;
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    }
}

/// Answers a refusal with an empty body and closes.
async fn refuse(mut io: BoxedIo, refusal: Refusal) -> Routed {
    let status = refusal.status();
    let response = format!(
        "HTTP/1.1 {status} {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        reason(status)
    );
    let _ = io.write_all(response.as_bytes()).await;
    let _ = io.shutdown().await;
    Routed::Http
}

/// Stream that first gives back bytes already read.
struct Rewind {
    prefix: Vec<u8>,
    position: usize,
    inner: BoxedIo,
}

impl AsyncRead for Rewind {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.position < self.prefix.len() {
            let rest = &self.prefix[self.position..];
            let count = rest.len().min(buf.remaining());
            buf.put_slice(&rest[..count]);
            self.position += count;
            if self.position == self.prefix.len() {
                self.prefix = Vec::new();
                self.position = 0;
            }
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Rewind {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
