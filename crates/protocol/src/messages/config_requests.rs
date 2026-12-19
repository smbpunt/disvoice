//! Configuration requests of an admin (F87 to F89).

use serde::{Deserialize, Serialize};

use crate::types::binary::ConfigRevision;
use crate::types::config::{ConfigText, DeletionPolicy};

/// Configuration request, tagged by the `type` field; carried by
/// `ClientMessage::Config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConfigRequest {
    /// Requests the current configuration; answer `config`.
    GetConfig,
    /// Asks what applying this TOML would change, without modifying
    /// anything; answer `config_plan`.
    PlanConfig {
        /// Desired configuration.
        toml: ConfigText,
        /// Revision received in `config`.
        base_revision: ConfigRevision,
    },
    /// Applies this TOML, entirely or not at all; answer `config_applied`.
    ApplyConfig {
        /// Desired configuration.
        toml: ConfigText,
        /// Revision received in `config`.
        base_revision: ConfigRevision,
        /// Deletions accepted or not (F89).
        deletions: DeletionPolicy,
    },
}
