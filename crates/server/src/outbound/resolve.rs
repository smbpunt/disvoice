//! Resolution of a host name, behind a trait: the system resolver in
//! production, a resolver written by hand in tests. The addresses it gives
//! are checked by the caller, never trusted.

use std::future::Future;
use std::io;
use std::net::IpAddr;
use std::pin::Pin;

/// Future of a resolution.
pub type ResolveFuture<'a> = Pin<Box<dyn Future<Output = io::Result<Vec<IpAddr>>> + Send + 'a>>;

/// Resolves a host name into addresses (called once per request, F403).
pub trait ResolveName: Send + Sync {
    /// Addresses of `name`, for port `port`.
    fn resolve<'a>(&'a self, name: &'a str, port: u16) -> ResolveFuture<'a>;
}

/// The system resolver (`getaddrinfo` on a blocking thread of Tokio). The
/// load drops it at its deadline; the thread may live until the system
/// call ends.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemResolver;

impl ResolveName for SystemResolver {
    fn resolve<'a>(&'a self, name: &'a str, port: u16) -> ResolveFuture<'a> {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name, port)).await?;
            Ok(found.map(|address| address.ip()).collect())
        })
    }
}
