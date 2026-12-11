//! Who makes a file request: the session that holds the token, asked to the
//! registry (F231). A refused token counts as a failure for the per-IP
//! limit; the rights themselves are decided by `rights`, never here.

use std::net::IpAddr;

use hyper::header::{self, HeaderMap};
use tokio::sync::{OwnedSemaphorePermit, watch};

use super::target::{Refusal, bearer};
use crate::hub::FileSession;
use crate::net::{AttemptEvent, Context};

/// Right to transfer, held for the duration of one request.
#[derive(Debug)]
pub(crate) struct Grant {
    /// Session of the request.
    pub(crate) session: FileSession,
    _slot: OwnedSemaphorePermit,
}

impl Grant {
    /// Resolves when the session closes.
    pub(crate) async fn closed(&mut self) {
        session_closed(&mut self.session.closed).await;
    }
}

/// Resolves when the session behind `closed` ends.
pub(crate) async fn session_closed(closed: &mut watch::Receiver<()>) {
    // `Err`: the sender fell with the session, which is the signal.
    while closed.changed().await.is_ok() {}
}

/// Session of the token of `headers`, and one of its 4 transfer slots.
pub(crate) async fn authorize(
    context: &Context,
    headers: &HeaderMap,
    ip: IpAddr,
) -> Result<Grant, Refusal> {
    let token = bearer(
        headers
            .get(header::AUTHORIZATION)
            .map(|value| value.as_bytes()),
    );
    let session = match token {
        Some(token) => context.hub.file_session(token).await.ok().flatten(),
        None => None,
    };
    let Some(session) = session else {
        // The listening loop may be stopping: nothing to count then.
        let _ = context.attempts.send(AttemptEvent::Fail { ip }).await;
        return Err(Refusal::Unauthorized);
    };
    let slot = session
        .slots
        .clone()
        .try_acquire_owned()
        .map_err(|_| Refusal::Busy)?;
    Ok(Grant {
        session,
        _slot: slot,
    })
}
