//! Audio address announced to clients in the server's ICE candidate.
//!
//! A configured IP is announced as is. A host name (a router's dynamic
//! DNS, for example) is resolved at startup then at
//! regular intervals: the server follows IP changes without
//! restarting, and keeps the last known address when the DNS does not answer.
//! The choice among the resolved addresses is a pure function
//! (`choose`), resolution goes through the [`Resolve`] trait.

mod choose;
mod own;
mod refresh;
mod resolver;

use std::net::SocketAddr;

use tokio::sync::watch;

use crate::config::{PublicAudioAddress, PublicHost};

pub(crate) use own::OwnAddresses;
pub(crate) use resolver::{Resolve, SystemResolver};

/// Current announced address; `None` as long as none is known, the
/// candidate then falls back to the listening address.
pub(crate) type Announced = watch::Receiver<Option<SocketAddr>>;

/// Announced address that never changes.
pub(crate) fn fixed(address: Option<SocketAddr>) -> Announced {
    watch::channel(address).1
}

/// Address announced for the configured public address, the UDP port
/// listening on `local`. A host name is resolved a first time before
/// returning control, then refreshed by a background task that stops
/// when nobody reads the address anymore.
pub(crate) async fn start<R: Resolve>(
    public: Option<&PublicAudioAddress>,
    local: SocketAddr,
    resolver: R,
) -> Announced {
    let Some(public) = public else {
        return fixed(None);
    };
    let port = public.port_or(local.port());
    match public.host() {
        PublicHost::Ip(ip) => {
            let address = SocketAddr::new(*ip, port);
            tracing::info!("audio address announced {address}");
            fixed(Some(address))
        }
        PublicHost::Name(name) => {
            let target = refresh::Target {
                name: name.clone(),
                port,
                bind: local.ip(),
            };
            refresh::spawn(target, resolver, refresh::Schedule::default()).await
        }
    }
}
