//! Accès du modèle d'application à l'état de chaque serveur, tenu par le
//! gestionnaire de serveurs (ou par une table en test).

use crate::servers::{ServerId, ServerManager};
use crate::state::ServerState;

/// États des serveurs connectés.
pub(crate) trait ServerStates {
    /// État d'un serveur, une fois synchronisé.
    fn state(&self, server: ServerId) -> Option<&ServerState>;
}

impl ServerStates for ServerManager {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        ServerManager::state(self, server)
    }
}

#[cfg(test)]
impl ServerStates for std::collections::HashMap<ServerId, ServerState> {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        self.get(&server)
    }
}
