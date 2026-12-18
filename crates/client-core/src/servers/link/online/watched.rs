//! Choices of the manager that an established connection follows:
//! microphone and headset (F140) and the status of the moment (F287).
//! Each change wakes the connection, which compares what it announced
//! with what is chosen and sends only the difference.

use disvoice_protocol::{ClientMessage, ErrorCode, ProfileRequest, SelfVoice, Status};
use tokio::sync::watch;

use super::Online;
use super::pending::Pending;
use crate::connection::ConnectionError;
use crate::servers::link::LinkShared;

/// What changed on the manager side.
pub(super) enum Change {
    /// Microphone and headset chosen.
    SelfVoice,
    /// Status of the moment.
    Status,
}

/// The manager's choices, followed from now on: what was chosen before is
/// already in `auth` and `join_voice`, or caught up at the start
/// ([`Online::announce_status`]).
pub(super) struct Watched {
    self_voice: Option<watch::Receiver<SelfVoice>>,
    status: Option<watch::Receiver<Status>>,
}

impl Watched {
    pub(super) fn new(shared: &LinkShared) -> Self {
        let mut self_voice = shared.self_voice.clone();
        self_voice.mark_unchanged();
        let mut status = shared.status.clone();
        status.mark_unchanged();
        Self {
            self_voice: Some(self_voice),
            status: Some(status),
        }
    }

    /// Next change; never ends once the manager is gone (the connection is
    /// then stopped by its own order).
    pub(super) async fn next(&mut self) -> Change {
        loop {
            tokio::select! {
                changed = changed(&mut self.self_voice) => if changed {
                    return Change::SelfVoice;
                },
                changed = changed(&mut self.status) => if changed {
                    return Change::Status;
                },
            }
        }
    }
}

/// Waits for a change of `receiver`; `false` once its sender is gone, after
/// which it waits forever.
async fn changed<T>(receiver: &mut Option<watch::Receiver<T>>) -> bool {
    let Some(open) = receiver else {
        return std::future::pending().await;
    };
    if open.changed().await.is_ok() {
        return true;
    }
    *receiver = None;
    false
}

impl Online<'_> {
    /// A change of the manager's choices, announced to the server.
    pub(super) async fn on_change(&mut self, change: Change) -> Result<(), ConnectionError> {
        match change {
            Change::SelfVoice => self.announce_self_voice().await,
            Change::Status => self.announce_status().await,
        }
    }

    /// Sends `set_status` if the status of the moment differs from the one
    /// the server holds for this session (F284, F287).
    pub(super) async fn announce_status(&mut self) -> Result<(), ConnectionError> {
        let chosen = *self.link.shared.status.borrow();
        let Some(status) = self.link.announced_status.announce(chosen) else {
            return Ok(());
        };
        let request = ProfileRequest::SetStatus { status };
        let request_id = self
            .connection
            .send(ClientMessage::Profile(request))
            .await?;
        self.pending.insert(request_id, Pending::Status(status));
        Ok(())
    }

    /// `set_status` refused: sent again at the next change or connection.
    pub(super) fn status_refused(&mut self, status: Status, error: ErrorCode) {
        tracing::debug!("status refused: {error:?}");
        self.link.announced_status.refused(status);
    }
}
