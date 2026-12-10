//! Resolution of a host name: the system DNS, or a fake in tests.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

/// Time left to the system resolver: `getaddrinfo` may wait
/// much longer when the DNS does not answer.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Resolves a host name into addresses.
pub(crate) trait Resolve: Send + Sync + 'static {
    /// Addresses of `name`, with port `port`.
    fn lookup(
        &self,
        name: &str,
        port: u16,
    ) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send;
}

/// System resolver (`getaddrinfo` on a Tokio thread), bounded
/// in time.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemResolver;

impl Resolve for SystemResolver {
    async fn lookup(&self, name: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        let lookup = tokio::net::lookup_host((name, port));
        match tokio::time::timeout(LOOKUP_TIMEOUT, lookup).await {
            Ok(found) => Ok(found?.collect()),
            Err(_) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the DNS did not answer in time",
            )),
        }
    }
}
