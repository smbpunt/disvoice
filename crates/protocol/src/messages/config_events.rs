//! Answers of the server to the configuration requests (F87 to F89).

use serde::{Deserialize, Serialize};

use crate::types::binary::ConfigRevision;
use crate::types::config::{ConfigChange, ConfigText};

/// Answer to a [`ConfigRequest`](crate::ConfigRequest), tagged by the `type`
/// field; carried by `ServerMessage::Config`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ConfigEvent {
    /// Current configuration, in answer to `get_config` (F87).
    Config {
        /// Same TOML as the server's file.
        toml: ConfigText,
        /// Revision of the described state.
        revision: ConfigRevision,
    },
    /// Plan of a TOML, in answer to `plan_config`; nothing is modified (F88).
    ConfigPlan {
        /// Current revision, which the plan applies to.
        revision: ConfigRevision,
        /// Changes, in order of application.
        changes: Vec<ConfigChange>,
    },
    /// Configuration applied, in answer to `apply_config` (F89).
    ConfigApplied {
        /// New revision.
        revision: ConfigRevision,
        /// Applied changes.
        changes: Vec<ConfigChange>,
    },
}
