//! Storage alert banner closed by an admin (F267): the closing is kept
//! by server address in `interface.json`, and the banner stays hidden
//! 7 days unless the threshold changes (rule in `storage_alert`).

use disvoice_protocol::StorageAlert;

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::super::storage_alert::close;
use super::super::AppModel;
use crate::state::rights::ServerRight;

impl AppModel {
    /// "Close" of the banner of the displayed server: only for one of its
    /// admins while the alert is there.
    pub(super) fn close_storage_alert(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let StorageAlert::NearLimit(near) = state.storage_alert() else {
            return Vec::new();
        };
        if !state.may(ServerRight::Administer) {
            return Vec::new();
        }
        let Some(slot) = self.slot(server) else {
            return Vec::new();
        };
        let address = slot.saved.address.to_string();
        let now = self.storage.clock.date();
        close(
            &mut self.interface.storage_alerts,
            address,
            near.threshold(),
            now,
        );
        vec![Command::SaveInterface(self.interface.clone())]
    }
}
