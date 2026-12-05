//! Résolution d'un nom d'hôte : le DNS du système, ou un faux en test.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

/// Temps laissé au résolveur du système : `getaddrinfo` peut attendre
/// bien plus longtemps quand le DNS ne répond pas.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Résout un nom d'hôte en adresses.
pub(crate) trait Resolve: Send + Sync + 'static {
    /// Adresses de `name`, avec le port `port`.
    fn lookup(
        &self,
        name: &str,
        port: u16,
    ) -> impl Future<Output = io::Result<Vec<SocketAddr>>> + Send;
}

/// Résolveur du système (`getaddrinfo` sur un thread de Tokio), borné
/// dans le temps.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SystemResolver;

impl Resolve for SystemResolver {
    async fn lookup(&self, name: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
        let lookup = tokio::net::lookup_host((name, port));
        match tokio::time::timeout(LOOKUP_TIMEOUT, lookup).await {
            Ok(found) => Ok(found?.collect()),
            Err(_) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "le DNS n'a pas répondu à temps",
            )),
        }
    }
}
