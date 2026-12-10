//! Server manager settings.

use std::sync::Arc;

use super::{Jitter, Keepalive, ReconnectPolicy, SystemJitter};

/// Manager settings.
#[derive(Clone)]
pub struct ManagerOptions {
    /// Attente entre deux tentatives de reconnexion.
    pub reconnect: ReconnectPolicy,
    /// Detection of a connection that went silent.
    pub keepalive: Keepalive,
    /// Jitter of the waits.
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
