//! Loading queue: 4 at once, 2 per domain, 32 waiting (30 s at most), the
//! rest dropped at once. Per-address limit: a connector wrapper (the
//! address is only known after resolution).

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

use crate::net::Connect;

pub const RUNNING: usize = 4;
pub const PER_DOMAIN: usize = 2;
pub const PER_ADDRESS: usize = 2;
pub const WAITING: usize = 32;
pub const WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    running: usize,
    per_domain: HashMap<String, usize>,
    waiting: VecDeque<(String, Instant, oneshot::Sender<Permit>)>,
    max_waiting: usize,
    max_domain: usize,
    expired: usize,
}

#[derive(Default)]
pub struct Queue {
    state: Mutex<State>,
}

pub struct Permit {
    queue: Arc<Queue>,
    domain: String,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut s = self.queue.state.lock().unwrap();
        s.running -= 1;
        *s.per_domain.get_mut(&self.domain).unwrap() -= 1;
        Queue::dispatch(&self.queue, &mut s);
    }
}

pub enum Admission {
    Started(Permit),
    Waiting(oneshot::Receiver<Permit>),
    Dropped,
}

impl Queue {
    fn free(s: &State, domain: &str) -> bool {
        s.running < RUNNING && s.per_domain.get(domain).copied().unwrap_or(0) < PER_DOMAIN
    }

    fn take(queue: &Arc<Self>, s: &mut State, domain: String) -> Permit {
        s.running += 1;
        let d = s.per_domain.entry(domain.clone()).or_insert(0);
        *d += 1;
        s.max_domain = s.max_domain.max(*d);
        Permit {
            queue: queue.clone(),
            domain,
        }
    }

    fn dispatch(queue: &Arc<Self>, s: &mut State) {
        let now = Instant::now();
        let before = s.waiting.len();
        s.waiting
            .retain(|(_, since, tx)| now.duration_since(*since) < WAIT && !tx.is_closed());
        s.expired += before - s.waiting.len();
        while s.running < RUNNING {
            let Some(i) = s.waiting.iter().position(|(d, _, _)| Self::free(s, d)) else {
                return;
            };
            let (domain, _, tx) = s.waiting.remove(i).unwrap();
            let permit = Self::take(queue, s, domain);
            // A receiver gone: the permit drops here and frees its place,
            // re-entering dispatch would deadlock, so release by hand.
            if let Err(p) = tx.send(permit) {
                s.running -= 1;
                *s.per_domain.get_mut(&p.domain).unwrap() -= 1;
                std::mem::forget(p);
            }
        }
    }

    pub fn submit(queue: &Arc<Self>, domain: String) -> Admission {
        let mut s = queue.state.lock().unwrap();
        if s.waiting.is_empty() && Self::free(&s, &domain) {
            return Admission::Started(Self::take(queue, &mut s, domain));
        }
        if s.waiting.len() >= WAITING {
            return Admission::Dropped;
        }
        let (tx, rx) = oneshot::channel();
        s.waiting.push_back((domain, Instant::now(), tx));
        s.max_waiting = s.max_waiting.max(s.waiting.len());
        Admission::Waiting(rx)
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        let s = self.state.lock().unwrap();
        (s.max_waiting, s.max_domain, s.expired)
    }
}

/// At most `PER_ADDRESS` connections per address.
pub struct Gate<C> {
    pub inner: C,
    pub per_ip: Mutex<HashMap<IpAddr, Arc<Semaphore>>>,
}

pub struct Gated<S> {
    inner: S,
    _permit: OwnedSemaphorePermit,
}

impl<C: Connect> Connect for Gate<C> {
    type Stream = Gated<C::Stream>;
    async fn connect(&self, addr: SocketAddr) -> io::Result<Self::Stream> {
        let sem = self
            .per_ip
            .lock()
            .unwrap()
            .entry(addr.ip())
            .or_insert_with(|| Arc::new(Semaphore::new(PER_ADDRESS)))
            .clone();
        let permit = sem.acquire_owned().await.map_err(io::Error::other)?;
        Ok(Gated {
            inner: self.inner.connect(addr).await?,
            _permit: permit,
        })
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Gated<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<S: AsyncWrite + Unpin> AsyncWrite for Gated<S> {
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
