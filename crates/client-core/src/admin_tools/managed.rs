//! Vraie connexion des outils : un serveur du [`ServerManager`], qui garde
//! la connexion, la reconnexion et l'état (connectés) à jour.
//!
//! Les réponses `config`, `config_plan` et `config_applied` arrivent comme
//! événements, avant l'`ack` de leur requête : elles sont prises dans le
//! flux du gestionnaire. Les autres événements lus pendant une requête
//! sont gardés pour l'appelant ([`ManagerLink::into_seen`]).

use std::time::Duration;

use disvoice_protocol::{
    BanDuration, ClientMessage, ConfigRevision, ConfigText, DeletionPolicy, ErrorCode, PublicKey,
    Role, ServerMessage, UserId,
};
use tokio::time::Instant;

use super::link::{ConfigLink, LinkError, ModerationLink, Presence, PresenceLink};
use crate::requests::{ConfigOutcome, ServerConfig};
use crate::servers::{
    ConnectionStatus, PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerId,
    ServerManager, StopReason,
};

/// Attente maximale de la connexion avant une requête.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// Attente maximale d'une réponse déjà annoncée par son `ack`.
const RESPONSE_WAIT: Duration = Duration::from_secs(5);

/// Les outils sur un serveur ajouté à un [`ServerManager`]. Le gestionnaire
/// est emprunté le temps d'un ou plusieurs appels d'outils : entre deux,
/// l'appelant continue de lire ses événements.
pub struct ManagerLink<'a> {
    manager: &'a mut ServerManager,
    server: ServerId,
    public_key: PublicKey,
    seen: Vec<ServerEvent>,
}

impl<'a> ManagerLink<'a> {
    /// Outils sur `server`, connecté avec l'identité de clé `public_key`.
    pub fn new(manager: &'a mut ServerManager, server: ServerId, public_key: PublicKey) -> Self {
        Self {
            manager,
            server,
            public_key,
            seen: Vec::new(),
        }
    }

    /// Événements lus pendant les requêtes, déjà appliqués à l'état du
    /// gestionnaire, dans l'ordre d'arrivée.
    pub fn into_seen(self) -> Vec<ServerEvent> {
        self.seen
    }

    /// Attend que la connexion soit établie, au plus [`CONNECT_WAIT`].
    async fn ready(&mut self) -> Result<(), LinkError> {
        let deadline = Instant::now() + CONNECT_WAIT;
        loop {
            let status = self.status();
            match status {
                ConnectionStatus::Connected => return Ok(()),
                ConnectionStatus::Stopped(_) => return Err(LinkError::Unavailable(status)),
                ConnectionStatus::Connecting | ConnectionStatus::Reconnecting { .. } => {}
            }
            match tokio::time::timeout_at(deadline, self.manager.next_event()).await {
                Ok(Some(event)) => self.seen.push(event),
                Ok(None) => return Err(LinkError::Interrupted),
                Err(_) => return Err(LinkError::Unavailable(status)),
            }
        }
    }

    /// Envoie une requête et attend son `ack`, en continuant de lire les
    /// événements.
    async fn request(&mut self, message: ClientMessage) -> Result<(), LinkError> {
        self.ready().await?;
        let pending = self
            .manager
            .submit(self.server, message)
            .map_err(|error| self.request_error(error))?;
        let answer = self.answer(pending).await;
        answer.map_err(|error| self.request_error(error))
    }

    async fn answer(&mut self, mut pending: PendingRequest) -> Result<(), RequestError> {
        loop {
            tokio::select! {
                biased;
                answer = &mut pending => return answer,
                event = self.manager.next_event() => match event {
                    Some(event) => self.seen.push(event),
                    None => return Err(RequestError::Interrupted),
                },
            }
        }
    }

    /// Requête de configuration : `ack`, puis sa réponse, arrivée avant.
    async fn config_request<T>(
        &mut self,
        message: ClientMessage,
        extract: fn(&ServerMessage) -> Option<T>,
    ) -> Result<T, LinkError> {
        self.request(message).await?;
        let deadline = Instant::now() + RESPONSE_WAIT;
        loop {
            if let Some(found) = self.take_seen(extract) {
                return Ok(found);
            }
            match tokio::time::timeout_at(deadline, self.manager.next_event()).await {
                Ok(Some(event)) => self.seen.push(event),
                Ok(None) => return Err(LinkError::Interrupted),
                Err(_) => return Err(LinkError::NoResponse),
            }
        }
    }

    /// Retire des événements lus le premier message de ce serveur que
    /// `extract` reconnaît.
    fn take_seen<T>(&mut self, extract: fn(&ServerMessage) -> Option<T>) -> Option<T> {
        let server = self.server;
        let (index, found) =
            self.seen
                .iter()
                .enumerate()
                .find_map(|(index, event)| match &event.kind {
                    ServerEventKind::Message(message) if event.server == server => {
                        extract(message).map(|found| (index, found))
                    }
                    ServerEventKind::Message(_)
                    | ServerEventKind::Status(_)
                    | ServerEventKind::Synchronized
                    | ServerEventKind::Voice(_) => None,
                })?;
        self.seen.remove(index);
        Some(found)
    }

    /// État de la connexion ; un serveur retiré compte comme arrêté.
    fn status(&self) -> ConnectionStatus {
        self.manager
            .status(self.server)
            .cloned()
            .unwrap_or(ConnectionStatus::Stopped(StopReason::Removed))
    }

    fn request_error(&self, error: RequestError) -> LinkError {
        match error {
            RequestError::Rejected(code) => LinkError::Rejected(code),
            RequestError::Interrupted => LinkError::Interrupted,
            RequestError::NotConnected | RequestError::StillRunning | RequestError::Reserved => {
                LinkError::Unavailable(self.status())
            }
            RequestError::UnknownServer => {
                LinkError::Unavailable(ConnectionStatus::Stopped(StopReason::Removed))
            }
        }
    }
}

impl ConfigLink for ManagerLink<'_> {
    async fn get_config(&mut self) -> Result<ServerConfig, LinkError> {
        self.config_request(ClientMessage::GetConfig, |message| {
            if let ServerMessage::Config { toml, revision } = message {
                Some(ServerConfig {
                    toml: toml.clone(),
                    revision: *revision,
                })
            } else {
                None
            }
        })
        .await
    }

    async fn plan_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> Result<ConfigOutcome, LinkError> {
        let message = ClientMessage::PlanConfig {
            toml,
            base_revision,
        };
        self.config_request(message, |message| {
            if let ServerMessage::ConfigPlan { revision, changes } = message {
                Some(ConfigOutcome {
                    revision: *revision,
                    changes: changes.clone(),
                })
            } else {
                None
            }
        })
        .await
    }

    async fn apply_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
        deletions: DeletionPolicy,
    ) -> Result<ConfigOutcome, LinkError> {
        let message = ClientMessage::ApplyConfig {
            toml,
            base_revision,
            deletions,
        };
        self.config_request(message, |message| {
            if let ServerMessage::ConfigApplied { revision, changes } = message {
                Some(ConfigOutcome {
                    revision: *revision,
                    changes: changes.clone(),
                })
            } else {
                None
            }
        })
        .await
    }
}

impl ModerationLink for ManagerLink<'_> {
    async fn kick(&mut self, user_id: UserId) -> Result<(), LinkError> {
        self.request(ClientMessage::Kick { user_id }).await
    }

    async fn ban(&mut self, user_id: UserId, duration: BanDuration) -> Result<(), LinkError> {
        self.request(ClientMessage::Ban { user_id, duration }).await
    }

    async fn unban(&mut self, public_key: PublicKey) -> Result<(), LinkError> {
        self.request(ClientMessage::Unban { public_key }).await
    }
}

impl PresenceLink for ManagerLink<'_> {
    fn public_key(&self) -> PublicKey {
        self.public_key
    }

    async fn presence(&mut self) -> Result<Presence, LinkError> {
        self.ready().await?;
        let state = self
            .manager
            .state(self.server)
            .ok_or(LinkError::Unavailable(ConnectionStatus::Connecting))?;
        // Aucune requête ne liste les connectés : ils sont dans l'état tenu
        // par les événements. Le rôle, lui, vient du serveur (accueil,
        // `role_changed`) : un non-admin est refusé comme pour les autres
        // outils (F85).
        match state.role() {
            Role::Admin => {}
            Role::Member => return Err(LinkError::Rejected(ErrorCode::Forbidden)),
        }
        Ok(Presence {
            me: state.user_id(),
            users: state.users().to_vec(),
        })
    }
}
