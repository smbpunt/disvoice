//! Réglages du gestionnaire de serveurs.

use std::sync::Arc;

use super::{Jitter, Keepalive, ReconnectPolicy, SystemJitter};

/// Réglages du gestionnaire.
#[derive(Clone)]
pub struct ManagerOptions {
    /// Attente entre deux tentatives de reconnexion.
    pub reconnect: ReconnectPolicy,
    /// Détection d'une connexion devenue muette.
    pub keepalive: Keepalive,
    /// Gigue des attentes.
    pub jitter: Arc<dyn Jitter>,
}

impl Default for ManagerOptions {
    fn default() -> Self {
        Self {
            reconnect: ReconnectPolicy::default(),
            keepalive: Keepalive::default(),
            jitter: Arc::new(SystemJitter),
        }
    }
}
