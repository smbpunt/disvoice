//! HTTP/1.1 client on `hyper`: one connection per request, opened on a
//! checked address; redirects by hand; one deadline; bounded body, gzip
//! bounded after decompression.

use std::future::Future;
use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Empty};
use hyper::body::{Bytes, Incoming};
use hyper::header::{
    ACCEPT, ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE, HOST, LOCATION, USER_AGENT,
};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

use crate::rule::{Refusal, Target, TargetHost, refused, target, target_of};

pub const LOAD_TIME: Duration = Duration::from_secs(10);
pub const PAGE_LIMIT: usize = 1_000_000;
pub const MAX_REDIRECTS: u32 = 3;
pub const HEAD_LIMIT: usize = 16 * 1024;

pub trait Resolve: Send + Sync {
    fn resolve(
        &self,
        name: &str,
        port: u16,
    ) -> impl Future<Output = io::Result<Vec<IpAddr>>> + Send;
}

pub trait Connect: Send + Sync {
    type Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static;
    /// Only ever gets an address, never a name.
    fn connect(&self, addr: SocketAddr) -> impl Future<Output = io::Result<Self::Stream>> + Send;
}

pub struct SystemResolver;
impl Resolve for SystemResolver {
    async fn resolve(&self, name: &str, port: u16) -> io::Result<Vec<IpAddr>> {
        Ok(tokio::net::lookup_host((name, port))
            .await?
            .map(|a| a.ip())
            .collect())
    }
}

pub struct TcpConnector;
impl Connect for TcpConnector {
    type Stream = TcpStream;
    async fn connect(&self, addr: SocketAddr) -> io::Result<TcpStream> {
        let s = TcpStream::connect(addr).await?;
        s.set_nodelay(true)?;
        Ok(s)
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    Refused(Refusal),
    Resolve,
    NameRefused,
    Connect,
    Tls,
    Http(String),
    Status(u16),
    NoLocation,
    TooManyRedirects,
    Deadline,
    TooLarge,
    Encoding,
}

pub struct Fetched {
    /// Body cut at the limit (only with `keep_truncated`).
    pub truncated: bool,
    pub final_url: url::Url,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub redirects: u32,
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub fn tls_with(roots: RootCertStore) -> TlsConnector {
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

pub fn webpki_tls() -> TlsConnector {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    tls_with(roots)
}

pub struct Client<R, C> {
    pub resolve: R,
    pub connect: C,
    pub tls: TlsConnector,
    pub own: Vec<IpAddr>,
    /// Measure only: keep the first `limit` bytes of a longer body
    /// instead of failing (F409 says fail).
    pub keep_truncated: bool,
}

impl<R: Resolve, C: Connect> Client<R, C> {
    /// Loads `link` (following at most 3 redirects), body within `limit`,
    /// everything within one deadline.
    pub async fn load(&self, link: &str, limit: usize, time: Duration) -> Result<Fetched, Fail> {
        let deadline = Instant::now() + time;
        let first = target(link).map_err(Fail::Refused)?;
        match tokio::time::timeout_at(deadline, self.follow(first, limit)).await {
            Ok(r) => r,
            Err(_) => Err(Fail::Deadline),
        }
    }

    async fn follow(&self, mut t: Target, limit: usize) -> Result<Fetched, Fail> {
        let mut redirects = 0;
        loop {
            let (resp, conn) = self.once(&t).await?;
            let status = resp.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if redirects == MAX_REDIRECTS {
                    return Err(Fail::TooManyRedirects);
                }
                let loc = resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or(Fail::NoLocation)?;
                let next = t.url.join(loc).map_err(|_| Fail::NoLocation)?;
                drop(resp);
                drop(conn);
                t = target_of(next).map_err(Fail::Refused)?;
                redirects += 1;
                continue;
            }
            if status != 200 {
                return Err(Fail::Status(status));
            }
            let content_type = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let (body, truncated) = read_body(resp, limit).await?;
            drop(conn);
            if truncated && !self.keep_truncated {
                return Err(Fail::TooLarge);
            }
            return Ok(Fetched {
                truncated,
                final_url: t.url,
                content_type,
                body,
                redirects,
            });
        }
    }

    async fn once(&self, t: &Target) -> Result<(Response<Incoming>, AbortOnDrop), Fail> {
        let ips = match &t.host {
            TargetHost::Ip(ip) => vec![*ip],
            TargetHost::Name(n) => self
                .resolve
                .resolve(n, t.port)
                .await
                .map_err(|_| Fail::Resolve)?,
        };
        // One refused address refuses the whole name (F403).
        if ips.is_empty() || ips.iter().any(|ip| refused(*ip, &self.own)) {
            return Err(Fail::NameRefused);
        }
        let mut stream = None;
        for ip in &ips {
            if let Ok(s) = self.connect.connect(SocketAddr::new(*ip, t.port)).await {
                stream = Some(s);
                break;
            }
        }
        let stream = stream.ok_or(Fail::Connect)?;
        let io: Box<dyn Io> = if t.https {
            let name = match &t.host {
                TargetHost::Name(n) => ServerName::try_from(n.clone()).map_err(|_| Fail::Tls)?,
                TargetHost::Ip(ip) => ServerName::IpAddress((*ip).into()),
            };
            Box::new(
                self.tls
                    .connect(name, stream)
                    .await
                    .map_err(|_| Fail::Tls)?,
            )
        } else {
            Box::new(stream)
        };
        let (mut sender, conn) = hyper::client::conn::http1::Builder::new()
            .max_buf_size(HEAD_LIMIT)
            .handshake::<_, Empty<Bytes>>(TokioIo::new(io))
            .await
            .map_err(|e| Fail::Http(e.to_string()))?;
        let task = AbortOnDrop(tokio::spawn(async move {
            let _ = conn.await;
        }));
        let req = Request::get(t.path())
            .header(HOST, t.host_header())
            .header(USER_AGENT, "Disvoice/0.9.0")
            .header(ACCEPT, "text/html,application/xhtml+xml,image/png,image/jpeg,image/webp,image/gif;q=0.9,*/*;q=0.5")
            .header(ACCEPT_ENCODING, "gzip")
            .body(Empty::new())
            .map_err(|e| Fail::Http(e.to_string()))?;
        let resp = sender
            .send_request(req)
            .await
            .map_err(|e| Fail::Http(e.to_string()))?;
        Ok((resp, task))
    }
}

struct Limited {
    buf: Vec<u8>,
    limit: usize,
}
impl Write for Limited {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.buf.len() + data.len() > self.limit {
            let room = self.limit - self.buf.len();
            self.buf.extend_from_slice(&data[..room]);
            return Err(io::Error::other("limit"));
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

enum Sink {
    Plain(Limited),
    Gz(flate2::write::GzDecoder<Limited>),
}

async fn read_body(resp: Response<Incoming>, limit: usize) -> Result<(Vec<u8>, bool), Fail> {
    let gzip = match resp.headers().get(CONTENT_ENCODING) {
        None => false,
        Some(v) => match v.to_str().map(|s| s.trim().to_ascii_lowercase()) {
            Ok(s) if s == "gzip" => true,
            Ok(s) if s == "identity" => false,
            _ => return Err(Fail::Encoding),
        },
    };
    let out = Limited {
        buf: Vec::new(),
        limit,
    };
    let mut sink = if gzip {
        Sink::Gz(flate2::write::GzDecoder::new(out))
    } else {
        Sink::Plain(out)
    };
    let mut body = resp.into_body();
    let mut raw = 0usize;
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|e| Fail::Http(e.to_string()))?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        raw += data.len();
        let r = match &mut sink {
            Sink::Plain(l) => l.write_all(&data),
            Sink::Gz(g) => g.write_all(&data),
        };
        if r.is_err() || raw > limit {
            let buf = match sink {
                Sink::Plain(l) => l.buf,
                Sink::Gz(mut g) => std::mem::take(&mut g.get_mut().buf),
            };
            return Ok((buf, true));
        }
    }
    match sink {
        Sink::Plain(l) => Ok((l.buf, false)),
        Sink::Gz(g) => g
            .finish()
            .map(|l| (l.buf, false))
            .map_err(|_| Fail::Encoding),
    }
}
