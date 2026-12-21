//! Fake sites on the loopback, run on their own runtime (allocations not
//! counted), fake resolver and fake connector (public address -> local site).

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::RootCertStore;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::net::{Connect, Resolve};

/// Pages served at `/page/<name>`: (content type, body).
pub type Pages = Arc<Mutex<HashMap<String, (String, Vec<u8>)>>>;

pub struct Site {
    pub port: u16,
    pub tls_port: u16,
    pub roots: RootCertStore,
    pub pages: Pages,
    /// Requests seen, by path.
    pub hits: Arc<Mutex<Vec<String>>>,
}

pub fn start() -> Site {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        crate::alloc::ignore_this_thread();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .on_thread_start(crate::alloc::ignore_this_thread)
            .build()
            .unwrap();
        rt.block_on(async move {
            let pages: Pages = Arc::default();
            let hits: Arc<Mutex<Vec<String>>> = Arc::default();
            let bomb = Arc::new(make_bomb());
            let plain = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tls = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let (acceptor, roots) = test_tls();
            tx.send(Site {
                port: plain.local_addr().unwrap().port(),
                tls_port: tls.local_addr().unwrap().port(),
                roots,
                pages: pages.clone(),
                hits: hits.clone(),
            })
            .unwrap();
            {
                let (pages, hits, bomb) = (pages.clone(), hits.clone(), bomb.clone());
                tokio::spawn(async move {
                    loop {
                        let Ok((s, _)) = tls.accept().await else {
                            continue;
                        };
                        let (acceptor, pages, hits, bomb) =
                            (acceptor.clone(), pages.clone(), hits.clone(), bomb.clone());
                        tokio::spawn(async move {
                            if let Ok(s) = acceptor.accept(s).await {
                                let _ = serve(s, pages, hits, bomb).await;
                            }
                        });
                    }
                });
            }
            loop {
                let Ok((s, _)) = plain.accept().await else {
                    continue;
                };
                let (pages, hits, bomb) = (pages.clone(), hits.clone(), bomb.clone());
                tokio::spawn(async move {
                    let _ = serve(s, pages, hits, bomb).await;
                });
            }
        });
    });
    rx.recv().unwrap()
}

fn test_tls() -> (tokio_rustls::TlsAcceptor, RootCertStore) {
    use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
    let mut ca_params = CertificateParams::new(vec![]).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = CertifiedIssuer::self_signed(ca_params, KeyPair::generate().unwrap()).unwrap();
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["tls.probe-site.com".to_owned()])
        .unwrap()
        .signed_by(&leaf_key, &ca)
        .unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(ca.der().clone()).unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let config = tokio_rustls::rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(leaf.der().to_vec())], key)
        .unwrap();
    (tokio_rustls::TlsAcceptor::from(Arc::new(config)), roots)
}

/// 1 GB of zeros, gzipped.
fn make_bomb() -> Vec<u8> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    let zeros = vec![0u8; 1 << 20];
    for _ in 0..1000 {
        enc.write_all(&zeros).unwrap();
    }
    enc.finish().unwrap()
}

const PAGE: &str = "<html><head><title>Fake page</title></head><body>ok</body></html>";

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    pages: Pages,
    hits: Arc<Mutex<Vec<String>>>,
    bomb: Arc<Vec<u8>>,
) -> io::Result<()> {
    let mut head = Vec::new();
    let mut b = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut b).await?;
        if n == 0 || head.len() > 16384 {
            return Ok(());
        }
        head.extend_from_slice(&b[..n]);
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let path = text
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_owned();
    hits.lock().unwrap().push(text.clone());
    let ok = |body: &str| {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        )
    };
    let redirect =
        |to: &str| format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\r\n");
    match path.as_str() {
        "/ok" | "/" => s.write_all(ok(PAGE).as_bytes()).await?,
        "/drip-head" => {
            for b in b"HTTP/1.1 200 OK\r\nX-Slow: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" {
                s.write_all(&[*b]).await?;
                s.flush().await?;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
        "/drip-body" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 100000\r\n\r\n").await?;
            loop {
                s.write_all(b"<").await?;
                s.flush().await?;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
        "/silent" => tokio::time::sleep(Duration::from_secs(3600)).await,
        "/slow" => {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            s.write_all(ok(PAGE).as_bytes()).await?;
        }
        "/endless" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n").await?;
            let chunk = vec![b'a'; 65536];
            loop {
                s.write_all(&chunk).await?;
            }
        }
        "/liar" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 100\r\n\r\n").await?;
            let chunk = vec![b'a'; 65536];
            for _ in 0..160 {
                s.write_all(&chunk).await?;
            }
        }
        "/liar-big" => {
            // Announces less than a page, sends more with no end: no length lies matter.
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 100000000\r\n\r\n").await?;
            let chunk = vec![b'a'; 65536];
            for _ in 0..160 {
                s.write_all(&chunk).await?;
            }
        }
        "/bomb" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Encoding: gzip\r\n\r\n").await?;
            s.write_all(&bomb).await?;
        }
        "/br" => s.write_all(b"HTTP/1.1 200 OK\r\nContent-Encoding: br\r\nContent-Length: 4\r\n\r\nabcd").await?,
        "/gzgz" => s.write_all(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip, gzip\r\nContent-Length: 4\r\n\r\nabcd").await?,
        "/bighead" => {
            s.write_all(b"HTTP/1.1 200 OK\r\n").await?;
            let line = format!("X-Big: {}\r\n", "a".repeat(1000));
            for _ in 0..1000 {
                s.write_all(line.as_bytes()).await?;
            }
            s.write_all(b"Content-Length: 0\r\n\r\n").await?;
        }
        p if p.starts_with("/head-") => {
            let k: usize = p[6..].parse().unwrap_or(1);
            s.write_all(format!("HTTP/1.1 200 OK\r\nX-Pad: {}\r\nContent-Length: 2\r\n\r\nok", "a".repeat(k - 60)).as_bytes()).await?;
        }
        "/onebighead" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nX-Big: ").await?;
            let chunk = vec![b'a'; 65536];
            for _ in 0..16 {
                s.write_all(&chunk).await?;
            }
            s.write_all(b"\r\nContent-Length: 0\r\n\r\n").await?;
        }
        "/continue" => loop {
            s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
        },
        "/chunkext" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5;a=").await?;
            let chunk = vec![b'a'; 65536];
            for _ in 0..16 {
                s.write_all(&chunk).await?;
            }
            s.write_all(b"\r\nhello\r\n0\r\n\r\n").await?;
        }
        "/trailers" => {
            s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n").await?;
            let line = format!("X-T: {}\r\n", "a".repeat(1000));
            for _ in 0..1000 {
                s.write_all(line.as_bytes()).await?;
            }
            s.write_all(b"\r\n").await?;
        }
        p if p.starts_with("/redir/") => {
            let n: u32 = p[7..].parse().unwrap_or(0);
            s.write_all(redirect(&format!("/redir/{}", n + 1)).as_bytes()).await?;
        }
        p if p.starts_with("/chain3/") => {
            let n: u32 = p[8..].parse().unwrap_or(0);
            if n < 3 {
                s.write_all(redirect(&format!("/chain3/{}", n + 1)).as_bytes()).await?;
            } else {
                s.write_all(ok(PAGE).as_bytes()).await?;
            }
        }
        "/to-10" => s.write_all(redirect("http://10.0.0.1/").as_bytes()).await?,
        "/to-meta" => s.write_all(redirect("http://169.254.169.254/latest/meta-data/").as_bytes()).await?,
        "/to-loop" => s.write_all(redirect("http://127.0.0.1/").as_bytes()).await?,
        "/to-dec" => s.write_all(redirect("http://2130706433/").as_bytes()).await?,
        "/to-name" => s.write_all(redirect("http://private.probe-name.com/").as_bytes()).await?,
        "/to-port" => s.write_all(redirect("http://pub.probe-a.com:8080/").as_bytes()).await?,
        "/to-file" => s.write_all(redirect("file:///etc/passwd").as_bytes()).await?,
        p if p.starts_with("/page/") => {
            let found = pages.lock().unwrap().get(&p[6..]).cloned();
            match found {
                Some((ct, body)) => {
                    s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes()).await?;
                    s.write_all(&body).await?;
                }
                None => s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await?,
            }
        }
        _ => s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await?,
    }
    s.flush().await?;
    let _ = s.shutdown().await;
    Ok(())
}

/// Resolver written by hand; counts its calls. A name in `flip` answers
/// its first address once, then its second.
#[derive(Default)]
pub struct FakeResolver {
    pub names: HashMap<String, Vec<IpAddr>>,
    pub flip: HashMap<String, (IpAddr, IpAddr)>,
    pub calls: Mutex<HashMap<String, u32>>,
    pub hang: bool,
}

impl FakeResolver {
    pub fn total_calls(&self) -> u32 {
        self.calls.lock().unwrap().values().sum()
    }
}

impl Resolve for FakeResolver {
    async fn resolve(&self, name: &str, _port: u16) -> io::Result<Vec<IpAddr>> {
        let n = {
            let mut c = self.calls.lock().unwrap();
            let e = c.entry(name.to_owned()).or_insert(0);
            *e += 1;
            *e
        };
        if self.hang {
            std::future::pending::<()>().await;
        }
        if let Some((a, b)) = self.flip.get(name) {
            return Ok(vec![if n == 1 { *a } else { *b }]);
        }
        self.names
            .get(name)
            .cloned()
            .ok_or_else(|| io::Error::other("unknown"))
    }
}

#[derive(Default)]
pub struct Counts {
    pub per_ip: HashMap<IpAddr, u32>,
    pub live: u32,
    pub live_ip: HashMap<IpAddr, u32>,
    pub max_live: u32,
    pub max_live_ip: u32,
}

/// Connector of the tests: any address goes to the local fake site (TLS
/// port for `tls_ips`); counts connections.
pub struct FakeConnector {
    pub port: u16,
    pub tls_port: u16,
    pub tls_ips: Vec<IpAddr>,
    pub counts: Arc<Mutex<Counts>>,
}

impl FakeConnector {
    pub fn new(site: &Site) -> Self {
        Self {
            port: site.port,
            tls_port: site.tls_port,
            tls_ips: vec![],
            counts: Arc::default(),
        }
    }
    pub fn total(&self) -> u32 {
        self.counts.lock().unwrap().per_ip.values().sum()
    }
    pub fn to(&self, ip: IpAddr) -> u32 {
        self.counts
            .lock()
            .unwrap()
            .per_ip
            .get(&ip)
            .copied()
            .unwrap_or(0)
    }
}

pub struct Counted {
    inner: TcpStream,
    ip: IpAddr,
    counts: Arc<Mutex<Counts>>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut c = self.counts.lock().unwrap();
        c.live -= 1;
        *c.live_ip.get_mut(&self.ip).unwrap() -= 1;
    }
}

impl AsyncRead for Counted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl AsyncWrite for Counted {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl Connect for FakeConnector {
    type Stream = Counted;
    async fn connect(&self, addr: SocketAddr) -> io::Result<Counted> {
        let ip = addr.ip();
        {
            let mut c = self.counts.lock().unwrap();
            *c.per_ip.entry(ip).or_insert(0) += 1;
            c.live += 1;
            let l = c.live_ip.entry(ip).or_insert(0);
            *l += 1;
            let l = *l;
            c.max_live = c.max_live.max(c.live);
            c.max_live_ip = c.max_live_ip.max(l);
        }
        let port = if self.tls_ips.contains(&ip) {
            self.tls_port
        } else {
            self.port
        };
        let counted = |inner| Counted {
            inner,
            ip,
            counts: self.counts.clone(),
        };
        match TcpStream::connect(("127.0.0.1", port)).await {
            Ok(s) => Ok(counted(s)),
            Err(e) => {
                // Undo the live count.
                let mut c = self.counts.lock().unwrap();
                c.live -= 1;
                *c.live_ip.get_mut(&ip).unwrap() -= 1;
                Err(e)
            }
        }
    }
}
