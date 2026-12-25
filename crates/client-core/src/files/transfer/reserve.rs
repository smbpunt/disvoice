//! Connections kept open between two reads: opening one costs several round
//! trips, more than most pictures. A connection comes back once its answer
//! is read whole, and leaves after a while, with its session, or when it is
//! found closed. An upload never uses one.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use http_body_util::Empty;
use hyper::body::Bytes;

use super::connect::Line;
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::servers::FileAccess;

/// Connections kept per server: as many as the transfers it allows at once.
const KEPT_PER_SERVER: usize = 4;

/// How long a connection waits for its next read: the server closes it
/// after 10 s without a request.
const KEPT_FOR: Duration = Duration::from_secs(8);

/// Connection of a read: its requests have no body.
pub(super) type ReadLine = Line<Empty<Bytes>>;

/// The connections kept, shared by the transfers of one engine.
#[derive(Clone, Default)]
pub(super) struct Reserve(Arc<Mutex<Shelf>>);

#[derive(Default)]
struct Shelf {
    /// Number of the last connection kept.
    last: u64,
    /// From the oldest to the most recent.
    kept: Vec<Kept>,
}

struct Kept {
    number: u64,
    server: Server,
    line: ReadLine,
}

/// Where a connection leads. The same address behind another certificate is
/// another server.
#[derive(PartialEq, Eq)]
struct Server {
    address: ServerAddress,
    fingerprint: Fingerprint,
}

impl Server {
    fn of(access: &FileAccess) -> Self {
        Self {
            address: access.address.clone(),
            fingerprint: access.fingerprint,
        }
    }
}

impl Reserve {
    /// The connection to the server of `access` used last, taken out.
    pub(super) fn take(&self, access: &FileAccess) -> Option<ReadLine> {
        let server = Server::of(access);
        let mut shelf = self.shelf();
        shelf.kept.retain(|kept| !kept.line.sender.is_closed());
        let index = shelf.kept.iter().rposition(|kept| kept.server == server)?;
        Some(shelf.kept.remove(index).line)
    }

    /// Keeps `line`, whose last answer was read whole, until its delay or
    /// the session of `access` ends.
    pub(super) fn keep(&self, access: &FileAccess, line: ReadLine) {
        let server = Server::of(access);
        let number = {
            let mut shelf = self.shelf();
            let same = |kept: &Kept| kept.server == server;
            if shelf.kept.iter().filter(|kept| same(kept)).count() >= KEPT_PER_SERVER
                && let Some(oldest) = shelf.kept.iter().position(same)
            {
                shelf.kept.remove(oldest);
            }
            shelf.last += 1;
            let number = shelf.last;
            shelf.kept.push(Kept {
                number,
                server,
                line,
            });
            number
        };
        // The reserve may go first: the engine stopped.
        let reserve = Arc::downgrade(&self.0);
        let ended = access.life.ended();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(KEPT_FOR, ended).await;
            if let Some(reserve) = reserve.upgrade() {
                Self(reserve).drop_kept(number);
            }
        });
    }

    /// Closes the connection kept under `number`, unless it was taken.
    fn drop_kept(&self, number: u64) {
        self.shelf().kept.retain(|kept| kept.number != number);
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Connections kept, whatever their server.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.shelf().kept.len()
    }
}
