//! Periodic refresh of the address announced for a host name.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use tokio::sync::watch;

use super::choose::{choose, is_local_only};
use super::{Announced, Resolve};
use crate::config::HostName;

/// Interval between two resolutions when an address is known. The
/// system resolver does not give the TTL; one minute follows a dynamic
/// DNS (usual TTLs of 60 to 300 s) without loading the resolver.
const REFRESH: Duration = Duration::from_secs(60);
/// Interval between two attempts as long as no address is known (DNS
/// not ready yet at NAS startup, for example).
const RETRY: Duration = Duration::from_secs(10);

/// Name to resolve, announced port and listening address of the UDP socket.
pub(super) struct Target {
    pub(super) name: HostName,
    pub(super) port: u16,
    pub(super) bind: IpAddr,
}

/// Pace of the resolutions.
#[derive(Debug, Clone, Copy)]
pub(super) struct Schedule {
    refresh: Duration,
    retry: Duration,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            refresh: REFRESH,
            retry: RETRY,
        }
    }
}

/// Resolution that yielded nothing announceable.
#[derive(Debug, thiserror::Error)]
enum ResolveError {
    /// The resolver failed (unknown name, silent DNS, timeout).
    #[error("{0}")]
    Lookup(io::Error),
    /// Addresses, but none that the socket can serve.
    #[error("no usable address among {0:?}")]
    Unusable(Vec<SocketAddr>),
}

/// Resolves `target` a first time, then launches the task that
/// refreshes it; it stops when all copies of the returned address
/// are gone.
pub(super) async fn spawn<R: Resolve>(
    target: Target,
    resolver: R,
    schedule: Schedule,
) -> Announced {
    let (sender, mut receiver) = watch::channel(None);
    let mut refresher = Refresher {
        target,
        resolver,
        sender,
        failing: false,
    };
    refresher.refresh().await;
    // The first resolution is part of the returned state, not of a change.
    receiver.mark_unchanged();
    tokio::spawn(refresher.run(schedule));
    receiver
}

/// State of the refresh task.
struct Refresher<R> {
    target: Target,
    resolver: R,
    sender: watch::Sender<Option<SocketAddr>>,
    /// The last resolution failed: the failure is already reported.
    failing: bool,
}

impl<R: Resolve> Refresher<R> {
    async fn run(mut self, schedule: Schedule) {
        loop {
            let wait = match *self.sender.borrow() {
                Some(_) => schedule.refresh,
                None => schedule.retry,
            };
            tokio::select! {
                () = self.sender.closed() => return,
                () = tokio::time::sleep(wait) => {}
            }
            self.refresh().await;
        }
    }

    async fn refresh(&mut self) {
        match self.resolve().await {
            Ok(address) => self.found(address),
            Err(error) => self.failed(&error),
        }
    }

    async fn resolve(&self) -> Result<SocketAddr, ResolveError> {
        let found = self
            .resolver
            .lookup(self.target.name.as_str(), self.target.port)
            .await
            .map_err(ResolveError::Lookup)?;
        choose(&found, self.target.bind).ok_or(ResolveError::Unusable(found))
    }

    /// Publishes `address` if it changes; logs only the changes.
    fn found(&mut self, address: SocketAddr) {
        self.failing = false;
        let changed = self.sender.send_if_modified(|current| {
            let changed = *current != Some(address);
            *current = Some(address);
            changed
        });
        if !changed {
            return;
        }
        let name = &self.target.name;
        tracing::info!("audio address announced {address}, resolved from {name}");
        if is_local_only(address.ip()) {
            tracing::warn!(
                "{address} (resolved from {name}) is reachable only on the local network: \
                 external clients will not get audio; check that the name points \
                 to the public IP"
            );
        }
    }

    /// Keeps the last known address; reports only the first failure
    /// of a series.
    fn failed(&mut self, error: &ResolveError) {
        if std::mem::replace(&mut self.failing, true) {
            return;
        }
        let name = &self.target.name;
        match *self.sender.borrow() {
            Some(last) => {
                tracing::warn!("resolution of {name} failed ({error}): {last} stays announced")
            }
            None => tracing::warn!(
                "resolution of {name} failed ({error}): the listening address is announced \
                 in the meantime, retrying every {} s",
                RETRY.as_secs()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Resolver that returns pre-written answers, then failures.
    #[derive(Clone, Default)]
    struct Scripted {
        answers: Arc<Mutex<VecDeque<io::Result<Vec<SocketAddr>>>>>,
        calls: Arc<AtomicUsize>,
    }

    impl Scripted {
        fn new(answers: Vec<io::Result<&str>>) -> Self {
            let answers = answers
                .into_iter()
                .map(|answer| answer.map(|text| vec![text.parse().unwrap()]))
                .collect();
            Self {
                answers: Arc::new(Mutex::new(answers)),
                calls: Arc::default(),
            }
        }
    }

    impl Resolve for Scripted {
        async fn lookup(&self, _name: &str, _port: u16) -> io::Result<Vec<SocketAddr>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let next = self.answers.lock().unwrap().pop_front();
            next.unwrap_or_else(|| Err(dns_down()))
        }
    }

    fn dns_down() -> io::Error {
        io::Error::new(io::ErrorKind::TimedOut, "DNS muet")
    }

    fn target() -> Target {
        Target {
            name: "ts.exemple.org".parse().unwrap(),
            port: 7444,
            bind: "0.0.0.0".parse().unwrap(),
        }
    }

    fn address(text: &str) -> Option<SocketAddr> {
        Some(text.parse().unwrap())
    }

    #[tokio::test(start_paused = true)]
    async fn follows_ip_changes() {
        let resolver = Scripted::new(vec![Ok("203.0.113.7:7444"), Ok("198.51.100.9:7444")]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), address("203.0.113.7:7444"));
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("198.51.100.9:7444"));
        assert_eq!(before.elapsed(), REFRESH);
    }

    #[tokio::test(start_paused = true)]
    async fn keeps_the_last_address_while_dns_fails() {
        let resolver = Scripted::new(vec![
            Ok("203.0.113.7:7444"),
            Err(dns_down()),
            Err(dns_down()),
            Ok("198.51.100.9:7444"),
        ]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        // Failures publish nothing: the next change is the
        // new address, three refreshes later.
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("198.51.100.9:7444"));
        assert_eq!(before.elapsed(), REFRESH * 3);
    }

    #[tokio::test(start_paused = true)]
    async fn starts_without_address_and_retries_quickly() {
        let resolver = Scripted::new(vec![Err(dns_down()), Ok("203.0.113.7:7444")]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), None);
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("203.0.113.7:7444"));
        assert_eq!(before.elapsed(), RETRY);
    }

    #[tokio::test(start_paused = true)]
    async fn unusable_answers_are_not_announced() {
        let resolver = Scripted::new(vec![Ok("[2001:db8::1]:7444")]);
        let announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn stops_when_nobody_reads_the_address() {
        let resolver = Scripted::new(vec![Ok("203.0.113.7:7444")]);
        let calls = Arc::clone(&resolver.calls);
        let announced = spawn(target(), resolver, Schedule::default()).await;
        drop(announced);
        tokio::time::sleep(REFRESH * 10).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
