//! Fake web site of the outbound tests (T142, then T146 and T150): scripted
//! answers by path, every request head recorded. It serves any byte stream
//! (the pipes of [`super::fake_net::FakeNet`]) and, for the client-side
//! checks, a real local port that counts its connections.

use std::collections::HashMap;
use std::io::Write;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

/// Longest request head read by the site.
const MAX_HEAD: usize = 64 * 1024;

/// A scripted answer.
#[derive(Debug, Clone)]
pub enum Route {
    /// A complete response: status, headers, body (with `Content-Length`).
    Page {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// Bytes written as they are, then the connection closed.
    Raw(Vec<u8>),
    /// `head`, then `piece` `times` times, waiting `every` before each.
    Repeat {
        head: Vec<u8>,
        piece: Vec<u8>,
        times: usize,
        every: Duration,
    },
    /// Bytes written one at a time, waiting the duration before each.
    Drip(Vec<u8>, Duration),
    /// Waits, then answers the route.
    Delayed(Duration, Box<Route>),
    /// Accepts the request and never answers.
    Silent,
    /// `gzip` stream of `megabytes` MiB of zeros, without `Content-Length`.
    GzipZeros { megabytes: usize },
}

impl Route {
    /// A `200` page of a content type.
    pub fn page(content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self::Page {
            status: 200,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: body.into(),
        }
    }

    /// A `302` to `location`.
    pub fn redirect(location: &str) -> Self {
        Self::Page {
            status: 302,
            headers: vec![("Location".into(), location.into())],
            body: b"redirect body".to_vec(),
        }
    }

    /// A response with only a status.
    pub fn status(status: u16) -> Self {
        Self::Page {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// `head` then `piece` forever, one write at a time (the reader stops).
    pub fn endless(head: &str, piece: Vec<u8>) -> Self {
        Self::Repeat {
            head: head.as_bytes().to_vec(),
            piece,
            times: usize::MAX,
            every: Duration::ZERO,
        }
    }

    /// `bytes`, one byte per `every`.
    pub fn drip(bytes: &[u8], every: Duration) -> Self {
        Self::Drip(bytes.to_vec(), every)
    }
}

/// A request received by the site.
#[derive(Debug, Clone)]
pub struct Recorded {
    /// Path and query.
    pub path: String,
    /// Header names (lowercase) and values, in order.
    pub headers: Vec<(String, String)>,
    /// The head, as received.
    pub raw: Vec<u8>,
}

impl Recorded {
    /// Value of a header.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// The site: routes and recorded requests, shared by its clones.
#[derive(Clone, Default)]
pub struct FakeSite {
    routes: Arc<Mutex<HashMap<String, Route>>>,
    requests: Arc<Mutex<Vec<Recorded>>>,
}

impl FakeSite {
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers `path` (path and query) with `route`; `404` elsewhere.
    pub fn route(&self, path: &str, route: Route) -> &Self {
        self.routes.lock().unwrap().insert(path.into(), route);
        self
    }

    /// Requests received so far.
    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }

    /// Serves one connection in a task.
    pub fn serve(&self, stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) {
        let site = self.clone();
        tokio::spawn(async move {
            let _ = site.answer(stream).await;
        });
    }

    /// Serves plain HTTP on a local port; the counter gives the number of
    /// connections it accepted.
    pub async fn listen(&self) -> (SocketAddr, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let accepted = Arc::new(AtomicUsize::new(0));
        let (site, counter) = (self.clone(), Arc::clone(&accepted));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                site.serve(stream);
            }
        });
        (address, accepted)
    }

    async fn answer(&self, mut stream: impl AsyncRead + AsyncWrite + Unpin) -> std::io::Result<()> {
        let Some(request) = read_head(&mut stream).await? else {
            return Ok(());
        };
        let route = self.routes.lock().unwrap().get(&request.path).cloned();
        self.requests.lock().unwrap().push(request);
        let route = route.unwrap_or_else(|| Route::status(404));
        write_route(&mut stream, route).await?;
        stream.flush().await?;
        let _ = stream.shutdown().await;
        Ok(())
    }
}

async fn read_head(stream: &mut (impl AsyncRead + Unpin)) -> std::io::Result<Option<Recorded>> {
    let mut raw = Vec::new();
    let mut buffer = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buffer).await?;
        if n == 0 || raw.len() > MAX_HEAD {
            return Ok(None);
        }
        raw.extend_from_slice(&buffer[..n]);
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let mut lines = text.split("\r\n");
    let path = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .unwrap_or("/")
        .to_owned();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    Ok(Some(Recorded { path, headers, raw }))
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        301 => "Moved Permanently",
        302 => "Found",
        404 => "Not Found",
        _ => "Status",
    }
}

async fn write_route(stream: &mut (impl AsyncWrite + Unpin), route: Route) -> std::io::Result<()> {
    match route {
        Route::Page {
            status,
            headers,
            body,
        } => {
            let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
            for (name, value) in headers {
                head.push_str(&format!("{name}: {value}\r\n"));
            }
            head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(&body).await
        }
        Route::Raw(bytes) => stream.write_all(&bytes).await,
        Route::Repeat {
            head,
            piece,
            times,
            every,
        } => {
            stream.write_all(&head).await?;
            write_slowly(stream, (0..times).map(|_| piece.as_slice()), every).await
        }
        Route::Drip(bytes, every) => write_slowly(stream, bytes.chunks(1), every).await,
        Route::Delayed(delay, route) => {
            tokio::time::sleep(delay).await;
            Box::pin(write_route(stream, *route)).await
        }
        Route::Silent => {
            std::future::pending::<()>().await;
            Ok(())
        }
        Route::GzipZeros { megabytes } => write_gzip_zeros(stream, megabytes).await,
    }
}

/// Writes each piece after waiting `every` (zero: a yield only).
async fn write_slowly<'a>(
    stream: &mut (impl AsyncWrite + Unpin),
    pieces: impl Iterator<Item = &'a [u8]>,
    every: Duration,
) -> std::io::Result<()> {
    for piece in pieces {
        if every.is_zero() {
            tokio::task::yield_now().await;
        } else {
            tokio::time::sleep(every).await;
        }
        stream.write_all(piece).await?;
        stream.flush().await?;
    }
    Ok(())
}

async fn write_gzip_zeros(
    stream: &mut (impl AsyncWrite + Unpin),
    megabytes: usize,
) -> std::io::Result<()> {
    let (first, next) = gzip_zero_blocks();
    let head = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: gzip\r\n\r\n";
    stream.write_all(head).await?;
    stream.write_all(&first).await?;
    for _ in 1..megabytes {
        stream.write_all(&next).await?;
    }
    Ok(())
}

/// A `gzip` header with the first MiB of zeros, then the deflate block of
/// one more MiB of zeros, repeatable (sync flushes, no final block).
fn gzip_zero_blocks() -> (Vec<u8>, Vec<u8>) {
    let zeros = vec![0u8; 1 << 20];
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&zeros).unwrap();
    encoder.flush().unwrap();
    let mut first = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    first.append(encoder.get_mut());
    encoder.write_all(&zeros).unwrap();
    encoder.flush().unwrap();
    let next = std::mem::take(encoder.get_mut());
    (first, next)
}
