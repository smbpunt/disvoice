//! Status of the moment, common to all servers (F284, F287): each
//! connection sends it in `auth` and by `set_status`. End of a session.

use disvoice_protocol::Status;

use super::{Entry, ServerManager};

impl Entry {
    /// Its session is lost: no more file requests, and nobody speaks any
    /// more in the state kept during the reconnection (F171).
    pub(super) fn session_lost(&mut self) {
        self.files = None;
        if let Some(state) = self.state.as_mut() {
            state.session_lost();
        }
    }
}

impl ServerManager {
    /// Status of the moment (F284, F287), `online` at the start: sent in the
    /// `auth` of each connection, reconnection and added server included,
    /// and by `set_status` to every connected server as soon as it changes.
    /// The same status again sends nothing, nor one this version does not know,
    /// which has no written form (F622).
    pub fn set_status(&self, status: Status) {
        if status == Status::Unknown {
            return;
        }
        self.status.send_if_modified(|current| {
            let changed = *current != status;
            *current = status;
            changed
        });
    }
}
