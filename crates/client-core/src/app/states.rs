//! Accès du modèle d'application à l'état de chaque serveur, tenu par le
//! gestionnaire de serveurs (ou par une table en test).

use disvoice_protocol::ChannelId;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::servers::{ServerId, ServerManager};
use crate::state::ServerState;

/// États des serveurs connectés.
pub(crate) trait ServerStates {
    /// État d'un serveur, une fois synchronisé.
    fn state(&self, server: ServerId) -> Option<&ServerState>;
    /// Canal vocal actif, tous serveurs confondus (F07).
    fn active_voice(&self) -> Option<(ServerId, ChannelId)>;
    /// Empreinte enregistrée pour cette adresse (F104, F107).
    fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint>;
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
}
