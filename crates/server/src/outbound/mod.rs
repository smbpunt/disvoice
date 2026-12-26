//! Outbound HTTP loads of the link previews (F402 to F409, F426) and of the
//! titles of the videos launched (F515): the only place where the server opens
//! a connection to a site. It knows nothing of the chat, of the previews nor
//! of the videos.
//!
//! A load goes through [`Outbound::open`] (link checked, name resolved once,
//! every address checked) then [`Opened::send`] (connection on a checked
//! address, redirects followed by hand), all under one [`Deadline`]. The
//! body is then read with a size limit given by the caller, in memory or in
//! chunks. No environment variable is read here: no proxy is ever used.

mod address;
mod authorities;
mod body;
mod connect;
mod deadline;
mod error;
mod fetch;
mod follow;
mod resolve;
mod target;
#[cfg(test)]
mod tests;

use std::net::IpAddr;
use std::sync::Arc;

use tokio_rustls::TlsConnector;

pub use address::VerifiedAddress;
pub use authorities::{Authorities, AuthorityError};
pub use body::{Chunks, Response};
pub use connect::{Connect, ConnectFuture, Socket, TcpConnector};
pub use deadline::{Deadline, LOAD_TIME};
pub use error::OutboundError;
pub use follow::{MAX_REDIRECTS, Opened, Step};
pub use resolve::{ResolveFuture, ResolveName, SystemResolver};
pub use target::TargetRefusal;

/// What a load must refuse besides the fixed rules: the blocked domains of
/// the settings (F398) and the server's own addresses (F405).
pub struct Rules {
    blocked: Box<dyn Fn(&str) -> bool + Send + Sync>,
    own_addresses: Vec<IpAddr>,
}

impl Rules {
    /// `blocked` answers whether a host name (lowercase ASCII, without a
    /// final dot) is forbidden; it is asked for the link and for every
    /// redirect, never for a link written with an address. `own_addresses`
    /// are refused like the ranges of F405.
    pub fn new(
        blocked: impl Fn(&str) -> bool + Send + Sync + 'static,
        own_addresses: Vec<IpAddr>,
    ) -> Self {
        Self {
            blocked: Box::new(blocked),
            own_addresses,
        }
    }

    /// No blocked domain and no address of the server.
    pub fn none() -> Self {
        Self::new(|_| false, Vec::new())
    }

    fn is_blocked(&self, name: &str) -> bool {
        (self.blocked)(name)
    }

    fn own_addresses(&self) -> &[IpAddr] {
        &self.own_addresses
    }
}

/// The outbound client: a resolver, a connector and the certificate
/// authorities, injected through the server options. Cheap to clone.
#[derive(Clone)]
pub struct Outbound {
    resolver: Arc<dyn ResolveName>,
    connector: Arc<dyn Connect>,
    tls: TlsConnector,
}

impl Outbound {
    /// Client over a resolver, a connector and authorities.
    pub fn new(
        resolver: Arc<dyn ResolveName>,
        connector: Arc<dyn Connect>,
        authorities: &Authorities,
    ) -> Self {
        Self {
            resolver,
            connector,
            tls: authorities.connector(),
        }
    }

    /// Production client: system resolver, TCP connector, embedded
    /// authorities of `webpki-roots`.
    pub fn system() -> Self {
        Self::new(
            Arc::new(SystemResolver),
            Arc::new(TcpConnector),
            &Authorities::webpki(),
        )
    }

    /// Checks `link`, resolves its host once and checks every address,
    /// without connecting: the caller learns the host and the addresses
    /// (to cap loads per domain or per address) before [`Opened::send`].
    pub async fn open<'a>(
        &'a self,
        link: &str,
        rules: &'a Rules,
        deadline: Deadline,
    ) -> Result<Opened<'a>, OutboundError> {
        Opened::new(self, link, rules, deadline).await
    }

    /// [`Outbound::open`] then [`Opened::send`].
    pub async fn fetch(
        &self,
        link: &str,
        rules: &Rules,
        deadline: Deadline,
    ) -> Result<Response, OutboundError> {
        self.open(link, rules, deadline).await?.send().await
    }
}
