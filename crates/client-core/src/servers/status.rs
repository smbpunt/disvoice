//! Status of the moment, common to all servers (F284, F287): each
//! connection sends it in `auth` and by `set_status`.

use disvoice_protocol::Status;

use super::ServerManager;

impl ServerManager {
    /// Status of the moment (F284, F287), `online` at the start: sent in the
    /// `auth` of each connection, reconnection and added server included,
    /// and by `set_status` to every connected server as soon as it changes.
    /// The same status again sends nothing.
    pub fn set_status(&self, status: Status) {
        self.status.send_if_modified(|current| {
            let changed = *current != status;
            *current = status;
            changed
        });
    }
}
