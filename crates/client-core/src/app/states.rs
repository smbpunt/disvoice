//! Access of the application model to the state of each server, held by the
//! server manager (or by a table in tests).

use disvoice_protocol::ChannelId;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::servers::{ServerId, ServerManager};
use crate::state::ServerState;

/// States of the connected servers.
pub(crate) trait ServerStates {
    /// State of a server, once synchronized.
    fn state(&self, server: ServerId) -> Option<&ServerState>;
    /// Canal vocal actif, tous serveurs confondus (F07).
    fn active_voice(&self) -> Option<(ServerId, ChannelId)>;
    /// Fingerprint recorded for this address (F104, F107).
    fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint>;
    /// Is the file session of the server open: connected, its token
    /// not refused? Nothing is fetched before (F300).
    fn files_open(&self, server: ServerId) -> bool;
}

impl ServerStates for ServerManager {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        ServerManager::state(self, server)
    }

    fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        ServerManager::active_voice(self)
    }

    fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        ServerManager::pinned(self, address)
    }

    fn files_open(&self, server: ServerId) -> bool {
        ServerManager::files_open(self, server)
    }
}
