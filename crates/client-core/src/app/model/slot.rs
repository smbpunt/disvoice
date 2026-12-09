//! Serveur ajouté à la liste et ce que l'interface en retient : canal
//! affiché, chat ou appel, pages d'historique demandées.

use std::collections::HashSet;

use disvoice_protocol::ChannelId;

use super::navigation::Pane;
use crate::server_list::SavedServer;
use crate::servers::{ConnectionStatus, ServerId};

/// Serveur ajouté et ce que l'interface en retient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) id: ServerId,
    pub(crate) saved: SavedServer,
    pub(crate) status: ConnectionStatus,
    /// Canal affiché sur ce serveur.
    pub(crate) channel: Option<ChannelId>,
    /// Chat ou vue d'appel, quand ce canal est le vocal où l'on est (F184).
    pub(crate) pane: Pane,
    /// Canaux dont la première page d'historique a été demandée depuis la
    /// dernière synchronisation.
    pub(super) fetched: HashSet<ChannelId>,
    /// Canaux dont une page d'historique est attendue.
    pub(crate) loading: HashSet<ChannelId>,
}

impl Slot {
    /// Connecté et synchronisé : requêtes possibles.
    pub(crate) fn is_online(&self) -> bool {
        self.status == ConnectionStatus::Connected
    }

    pub(super) fn new(id: ServerId, saved: SavedServer, status: ConnectionStatus) -> Self {
        Self {
            id,
            saved,
            status,
            channel: None,
            pane: Pane::Chat,
            fetched: HashSet::new(),
            loading: HashSet::new(),
        }
    }
}
