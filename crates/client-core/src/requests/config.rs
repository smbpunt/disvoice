//! Requêtes de configuration (F87 à F89), réservées aux admins. Le client
//! envoie et reçoit du TOML : l'analyse, la différence et le plan sont
//! faits par le serveur.

use disvoice_protocol::{
    ClientMessage, ConfigChange, ConfigRevision, ConfigText, DeletionPolicy, ServerMessage,
};

use crate::connection::{Connection, ConnectionError};

/// Configuration courante du serveur, reçue par `get_config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// TOML commenté, même texte que le fichier du serveur.
    pub toml: ConfigText,
    /// Révision à rendre dans `plan_config` et `apply_config`.
    pub revision: ConfigRevision,
}

/// Changements d'un plan, ou changements appliqués.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigOutcome {
    /// Révision de l'état sur lequel porte le plan ; après une
    /// application, la nouvelle révision.
    pub revision: ConfigRevision,
    /// Changements, dans l'ordre d'application.
    pub changes: Vec<ConfigChange>,
}

impl Connection {
    /// Lit la configuration courante (F87).
    pub async fn get_config(&mut self) -> Result<ServerConfig, ConnectionError> {
        self.request(ClientMessage::GetConfig).await?;
        self.take_message(|message| match message {
            ServerMessage::Config { toml, revision } => Ok(ServerConfig { toml, revision }),
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// Ce qu'appliquer `toml` changerait, sans rien modifier (F88).
    /// `config_conflict` si l'état a changé depuis `base_revision`.
    pub async fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> Result<ConfigOutcome, ConnectionError> {
        self.request(ClientMessage::PlanConfig {
            toml,
            base_revision,
        })
        .await?;
        self.take_message(|message| match message {
            ServerMessage::ConfigPlan { revision, changes } => {
                Ok(ConfigOutcome { revision, changes })
            }
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }

    /// Applique `toml`, en entier ou pas du tout (F89) ; avec
    /// `DeletionPolicy::Refuse`, un plan qui supprime quelque chose répond
    /// `deletions_not_allowed`.
    pub async fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> Result<ConfigOutcome, ConnectionError> {
        self.request(ClientMessage::ApplyConfig {
            toml,
            base_revision,
            deletions,
        })
        .await?;
        self.take_message(|message| match message {
            ServerMessage::ConfigApplied { revision, changes } => {
                Ok(ConfigOutcome { revision, changes })
            }
            unrelated => Err(Box::new(unrelated)),
        })
        .await
    }
}
