//! The way of a load to the service (F421, F422): before each connection,
//! a step asks the queue for its domain and its addresses, and a closed
//! domain is refused; a site that does not answer is reported, struck in
//! its own domain.

use std::future::Future;
use std::net::IpAddr;

use tokio::sync::{mpsc, oneshot};

use super::limits::Domain;
use super::pipeline::LoadFailure;
use super::queue::Ticket;
use crate::outbound::OutboundError;

/// What the queue answers a step of a load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Granted {
    /// It connects now.
    Connect,
    /// Its domain is closed (F422): no connection.
    Closed,
}

/// A step of a load about to connect: the demand, the domain and the
/// addresses of that step, and where to say whether it may.
#[derive(Debug)]
pub(crate) struct Resolved {
    pub(crate) ticket: Ticket,
    pub(crate) domain: Domain,
    pub(crate) addresses: Vec<IpAddr>,
    pub(crate) go: oneshot::Sender<Granted>,
}

/// What a load tells the service.
#[derive(Debug)]
pub(crate) enum FromLoad {
    /// A step asks to connect.
    Step(Resolved),
    /// A site of this domain did not answer (connection, deadline, TLS).
    Struck(Domain),
}

/// The way of a load to the queue (F421) and to the memory of failures
/// (F422).
#[derive(Debug, Clone)]
pub(crate) struct Gate {
    pub(crate) ticket: Ticket,
    pub(crate) queue: mpsc::Sender<FromLoad>,
}

impl Gate {
    /// Waits until the queue lets the step connect to `domain` at
    /// `addresses`; an error once the queue is gone (server stopping).
    pub(super) async fn cleared(
        &self,
        domain: Domain,
        addresses: Vec<IpAddr>,
    ) -> Result<Granted, OutboundError> {
        let (go, cleared) = oneshot::channel();
        let resolved = Resolved {
            ticket: self.ticket,
            domain,
            addresses,
            go,
        };
        let sent = self.queue.send(FromLoad::Step(resolved)).await;
        sent.map_err(|_| OutboundError::Deadline)?;
        cleared.await.map_err(|_| OutboundError::Deadline)
    }

    /// Tells that a site of `domain` did not answer.
    pub(super) async fn struck(&self, domain: Domain) {
        // The service stops only with the server.
        let _ = self.queue.send(FromLoad::Struck(domain)).await;
    }

    /// Runs `read`, the reading of the body of a step at `domain`: a site
    /// that stops answering there is struck in that domain.
    pub(super) async fn watch<T>(
        &self,
        domain: Domain,
        read: impl Future<Output = Result<T, LoadFailure>>,
    ) -> Result<T, LoadFailure> {
        let read = read.await;
        if let Err(failure) = &read
            && failure.is_site_failure()
        {
            self.struck(domain).await;
        }
        read
    }
}
