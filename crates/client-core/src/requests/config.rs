//! Configuration requests (F87 to F89), reserved for admins. The client
//! sends and receives TOML: parsing, diff and plan are
//! done by the server.

use disvoice_protocol::{
    ClientMessage, ConfigChange, ConfigEvent, ConfigRequest, ConfigRevision, ConfigText,
    DeletionPolicy, ServerMessage,
};

use crate::connection::{Connection, ConnectionError};

/// Current server configuration, received through `get_config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// Commented TOML, same text as the server's file.
    pub toml: ConfigText,
    /// Revision to pass in `plan_config` and `apply_config`.
    pub revision: ConfigRevision,
}

/// Changes of a plan, or applied changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOutcome {
    /// Revision of the state the plan applies to; after an
    /// apply, the new revision.
    pub revision: ConfigRevision,
    /// Changes, in order of application.
    pub changes: Vec<ConfigChange>,
}

impl Connection {
    /// Reads the current configuration (F87).
    pub async fn get_config(&mut self) -> Result<ServerConfig, ConnectionError> {
        self.request(ClientMessage::Config(ConfigRequest::GetConfig))
            .await?;
        self.take_message(|message| match message {
            ServerMessage::Config(ConfigEvent::Config { toml, revision }) => {
                Ok(ServerConfig { toml, revision })
            }
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// What applying `toml` would change, without modifying anything (F88).
    /// `config_conflict` if the state changed since `base_revision`.
    pub async fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> Result<ConfigOutcome, ConnectionError> {
        self.request(ClientMessage::Config(ConfigRequest::PlanConfig {
            toml,
            base_revision,
        }))
        .await?;
        self.take_message(|message| match message {
            ServerMessage::Config(ConfigEvent::ConfigPlan { revision, changes }) => {
                Ok(ConfigOutcome { revision, changes })
            }
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// Applies `toml`, entirely or not at all (F89); with
    /// `DeletionPolicy::Refuse`, a plan that deletes something answers
    /// `deletions_not_allowed`.
    pub async fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> Result<ConfigOutcome, ConnectionError> {
        self.request(ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml,
            base_revision,
            deletions,
        }))
        .await?;
        self.take_message(|message| match message {
            ServerMessage::Config(ConfigEvent::ConfigApplied { revision, changes }) => {
                Ok(ConfigOutcome { revision, changes })
            }
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }
}
