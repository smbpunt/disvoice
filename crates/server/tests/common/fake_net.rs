//! Fake network of the outbound tests: a resolver written by hand and a
//! connector that plugs any public address on a [`FakeSite`] through an
//! in-memory pipe (deterministic under the paused Tokio clock). The test
//! addresses are ordinary public addresses, never contacted.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use disvoice_server::outbound::{
    Connect, ConnectFuture, Deadline, Outbound, OutboundError, ResolveFuture, ResolveName, Rules,
    Socket, VerifiedAddress,
};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio_rustls::TlsAcceptor;

use super::fake_site::FakeSite;
use super::fake_tls::TestAuthority;

/// Size of the in-memory pipe of a connection.
const PIPE: usize = 64 * 1024;

/// Resolver of the tests: scripted answers by name, calls counted.
#[derive(Default)]
pub struct FakeResolver {
    /// Successive answers of a name; the last one stays.
    answers: Mutex<HashMap<String, VecDeque<Vec<IpAddr>>>>,
    hanging: Mutex<HashSet<String>>,
    calls: Mutex<Vec<String>>,
}

impl FakeResolver {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// `name` resolves to `addresses`.
    pub fn set(&self, name: &str, addresses: &[&str]) -> &Self {
        self.sequence(name, &[addresses])
    }

    /// `name` answers each list in turn, then the last one again.
    pub fn sequence(&self, name: &str, answers: &[&[&str]]) -> &Self {
        let answers = answers
            .iter()
            .map(|list| list.iter().map(|a| a.parse().unwrap()).collect())
            .collect();
        self.answers.lock().unwrap().insert(name.into(), answers);
        self
    }

    /// `name` never answers.
    pub fn hang(&self, name: &str) -> &Self {
        self.hanging.lock().unwrap().insert(name.into());
        self
    }

    /// Calls for `name`.
    pub fn calls(&self, name: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|n| *n == name)
            .count()
    }

    /// All calls.
    pub fn total_calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn answer(&self, name: &str) -> io::Result<Vec<IpAddr>> {
        let mut answers = self.answers.lock().unwrap();
        let list = answers
            .get_mut(name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown name"))?;
        if list.len() > 1 {
            Ok(list.pop_front().unwrap_or_default())
        } else {
            Ok(list.front().cloned().unwrap_or_default())
        }
    }
}

impl ResolveName for FakeResolver {
    fn resolve<'a>(&'a self, name: &'a str, _port: u16) -> ResolveFuture<'a> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(name.to_owned());
            if self.hanging.lock().unwrap().contains(name) {
                std::future::pending::<()>().await;
            }
            self.answer(name)
        })
    }
}

/// Connections counted by the fake network.
#[derive(Debug, Default, Clone)]
pub struct Counts {
    /// Addresses received by the connector, in order.
    pub received: Vec<VerifiedAddress>,
    /// Connections open now, and the most at once.
    pub live: usize,
    pub max_live: usize,
    /// Connections open now by address, and the most at once for one.
    pub live_by_address: HashMap<IpAddr, usize>,
    pub max_live_by_address: usize,
}

/// Connector of the tests: an address served in TLS by its acceptor, or in
/// plain HTTP, by the site; an unreachable address refuses.
pub struct FakeNet {
    site: FakeSite,
    tls: Mutex<HashMap<IpAddr, TlsAcceptor>>,
    unreachable: Mutex<HashSet<IpAddr>>,
    counts: Arc<Mutex<Counts>>,
}

impl FakeNet {
    pub fn new(site: &FakeSite) -> Arc<Self> {
        Arc::new(Self {
            site: site.clone(),
            tls: Mutex::default(),
            unreachable: Mutex::default(),
            counts: Arc::default(),
        })
    }

    /// `address` speaks TLS with `acceptor`'s certificate.
    pub fn tls(&self, address: &str, acceptor: TlsAcceptor) -> &Self {
        let address = address.parse().unwrap();
        self.tls.lock().unwrap().insert(address, acceptor);
        self
    }

    /// `address` refuses connections.
    pub fn unreachable(&self, address: &str) -> &Self {
        self.unreachable
            .lock()
            .unwrap()
            .insert(address.parse().unwrap());
        self
    }

    /// Counts so far.
    pub fn counts(&self) -> Counts {
        self.counts.lock().unwrap().clone()
    }

    /// Connections asked so far, to any address.
    pub fn connections(&self) -> usize {
        self.counts.lock().unwrap().received.len()
    }

    /// Connections asked so far to `address`.
    pub fn connections_to(&self, address: &str) -> usize {
        let address: IpAddr = address.parse().unwrap();
        let counts = self.counts.lock().unwrap();
        counts.received.iter().filter(|a| a.ip() == address).count()
    }

    fn open(&self, address: VerifiedAddress) -> io::Result<Box<dyn Socket>> {
        let ip = address.ip();
        {
            let mut counts = self.counts.lock().unwrap();
            counts.received.push(address);
            if self.unreachable.lock().unwrap().contains(&ip) {
                return Err(io::Error::from(io::ErrorKind::ConnectionRefused));
            }
            counts.live += 1;
            counts.max_live = counts.max_live.max(counts.live);
            let live = counts.live_by_address.entry(ip).or_default();
            *live += 1;
            let live = *live;
            counts.max_live_by_address = counts.max_live_by_address.max(live);
        }
        let (client, server) = tokio::io::duplex(PIPE);
        match self.tls.lock().unwrap().get(&ip).cloned() {
            Some(acceptor) => {
                let site = self.site.clone();
                tokio::spawn(async move {
                    if let Ok(stream) = acceptor.accept(server).await {
                        site.serve(stream);
                    }
                });
            }
            None => self.site.serve(server),
        }
        Ok(Box::new(Counted {
            inner: client,
            ip,
            counts: Arc::clone(&self.counts),
        }))
    }
}

impl Connect for FakeNet {
    fn connect(&self, address: VerifiedAddress) -> ConnectFuture<'_> {
        Box::pin(async move { self.open(address) })
    }
}

/// The client end of a connection; closing it updates the counts.
struct Counted {
    inner: DuplexStream,
    ip: IpAddr,
    counts: Arc<Mutex<Counts>>,
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut counts = self.counts.lock().unwrap();
        counts.live -= 1;
        if let Some(live) = counts.live_by_address.get_mut(&self.ip) {
            *live -= 1;
        }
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

/// A fake world: one site, its network, a resolver and a test authority,
/// and the outbound client over them.
pub struct FakeWorld {
    pub site: FakeSite,
    pub net: Arc<FakeNet>,
    pub resolver: Arc<FakeResolver>,
    pub authority: TestAuthority,
    pub outbound: Outbound,
}

impl FakeWorld {
    pub fn new() -> Self {
        let site = FakeSite::new();
        let net = FakeNet::new(&site);
        let resolver = FakeResolver::new();
        let authority = TestAuthority::new();
        let outbound = Outbound::new(
            Arc::clone(&resolver) as Arc<dyn ResolveName>,
            Arc::clone(&net) as Arc<dyn Connect>,
            &authority.authorities(),
        );
        Self {
            site,
            net,
            resolver,
            authority,
            outbound,
        }
    }

    /// Loads `link` and reads its body in memory within `limit`.
    pub async fn load(
        &self,
        link: &str,
        rules: &Rules,
        limit: usize,
    ) -> Result<Vec<u8>, OutboundError> {
        let response = self.outbound.fetch(link, rules, Deadline::start()).await?;
        response.read_to_end(limit).await
    }
}
