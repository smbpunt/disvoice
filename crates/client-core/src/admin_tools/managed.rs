//! Real connection of the tools: a [`ServerManager`] server, which keeps
//! the connection, reconnection and state (connected users) up to date.
//!
//! The `config`, `config_plan` and `config_applied` responses arrive as
//! events, before the `ack` of their request, and `storage`,
//! `cleanup_plan` and `cleanup_applied` just after it: they are taken from
//! the manager's stream. The other events read during a request
//! are kept for the caller ([`ManagerLink::into_seen`]).

use std::time::Duration;

use disvoice_protocol::{
    ApplyCleanup, BanDuration, ChannelId, ChannelName, CleanupAction, CleanupCount, CleanupReport,
    CleanupTarget, ClientMessage, ConfigEvent, ConfigRequest, ConfigRevision, ConfigText,
    DeletionPolicy, ErrorCode, FileRequest, Profile, ProfileEvent, ProfileRequest, PublicKey,
    ServerMessage, StorageReport, UserId,
};
use tokio::time::Instant;

use super::link::{
    ConfigLink, LinkError, MemberLink, ModerationLink, Presence, PresenceLink, StorageLink,
};
use crate::requests::{ConfigOutcome, ServerConfig};
use crate::servers::replies::PendingReply;
use crate::servers::{
    ConnectionStatus, PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerId,
    ServerManager, StopReason,
};
use crate::state::rights::ServerRight;

/// Maximum wait for the connection before a request.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// Maximum wait for a response already announced by its `ack`.
const RESPONSE_WAIT: Duration = Duration::from_secs(5);

/// The tools on a server added to a [`ServerManager`]. The manager
/// is borrowed for the duration of one or more tool calls: in between,
/// the caller keeps reading its events.
pub struct ManagerLink<'a> {
    manager: &'a mut ServerManager,
    server: ServerId,
    public_key: PublicKey,
    seen: Vec<ServerEvent>,
}

impl<'a> ManagerLink<'a> {
    /// Tools on `server`, connected with the identity of key `public_key`.
    pub fn new(manager: &'a mut ServerManager, server: ServerId, public_key: PublicKey) -> Self {
        Self {
            manager,
            server,
            public_key,
            seen: Vec::new(),
        }
    }

    /// Events read during the requests, already applied to the
    /// manager's state, in order of arrival.
    pub fn into_seen(self) -> Vec<ServerEvent> {
        self.seen
    }

    /// Waits for the connection to be established, at most [`CONNECT_WAIT`].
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

    /// Sends a request and waits for its `ack`, while continuing to read
    /// events.
    async fn request(&mut self, message: ClientMessage) -> Result<(), LinkError> {
        self.ready().await?;
        let pending = self
            .manager
            .submit(self.server, message)
            .map_err(|error| self.request_error(error))?;
        let answer = self.answer(pending).await;
        answer.map_err(|error| self.request_error(error))
    }

    /// Waits for the message that answers an [`ServerManager::ask`], at
    /// most [`CONNECT_WAIT`], while continuing to read events.
    async fn reply(&mut self, mut pending: PendingReply) -> Result<ServerMessage, LinkError> {
        let deadline = Instant::now() + CONNECT_WAIT;
        loop {
            tokio::select! {
                biased;
                answer = &mut pending => {
                    return answer.map_err(|error| self.request_error(error));
                }
                event = self.manager.next_event() => match event {
                    Some(event) => self.seen.push(event),
                    None => return Err(LinkError::Interrupted),
                },
                () = tokio::time::sleep_until(deadline) => return Err(LinkError::NoResponse),
            }
        }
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

    /// Request answered by a message of its own: `ack`, then its response,
    /// which may have arrived earlier.
    async fn answered_request<T>(
        &mut self,
        message: ClientMessage,
        extract: impl Fn(&ServerMessage) -> Option<T>,
    ) -> Result<T, LinkError> {
        self.request(message).await?;
        let deadline = Instant::now() + RESPONSE_WAIT;
        loop {
            if let Some(found) = self.take_seen(&extract) {
                return Ok(found);
            }
            match tokio::time::timeout_at(deadline, self.manager.next_event()).await {
                Ok(Some(event)) => self.seen.push(event),
                Ok(None) => return Err(LinkError::Interrupted),
                Err(_) => return Err(LinkError::NoResponse),
            }
        }
    }

    /// Removes from the events read the first message of this server that
    /// `extract` recognises.
    fn take_seen<T>(&mut self, extract: &impl Fn(&ServerMessage) -> Option<T>) -> Option<T> {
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

    /// Connection state; a removed server counts as stopped.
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
            RequestError::NotConnected
            | RequestError::StillRunning
            | RequestError::Reserved
            | RequestError::Inconsistent
            | RequestError::UnknownValue => LinkError::Unavailable(self.status()),
            RequestError::UnknownServer => {
                LinkError::Unavailable(ConnectionStatus::Stopped(StopReason::Removed))
            }
        }
    }
}

impl ConfigLink for ManagerLink<'_> {
    async fn get_config(&mut self) -> Result<ServerConfig, LinkError> {
        self.answered_request(ClientMessage::Config(ConfigRequest::GetConfig), |message| {
            if let ServerMessage::Config(ConfigEvent::Config { toml, revision }) = message {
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
        let message = ClientMessage::Config(ConfigRequest::PlanConfig {
            toml,
            base_revision,
        });
        self.answered_request(message, |message| {
            if let ServerMessage::Config(ConfigEvent::ConfigPlan { revision, changes }) = message {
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
        let message = ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml,
            base_revision,
            deletions,
        });
        self.answered_request(message, |message| {
            if let ServerMessage::Config(ConfigEvent::ConfigApplied { revision, changes }) = message
            {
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
        // No request lists the connected users: they are in the state kept
        // up to date by the events. The role, for its part, comes from the server (welcome,
        // `role_changed`): a non-admin is refused as for the other
        // tools (F85).
        if !state.may(ServerRight::Administer) {
            return Err(LinkError::Rejected(ErrorCode::Forbidden));
        }
        Ok(Presence {
            me: state.user_id(),
            users: state.users().to_vec(),
            features: state.profile_features(),
        })
    }
}

impl MemberLink for ManagerLink<'_> {
    async fn profile(&mut self, user_id: UserId) -> Result<Profile, LinkError> {
        self.ready().await?;
        let message = ClientMessage::Profile(ProfileRequest::FetchProfile { user_id });
        // The connection hands over the `profile` that carries the
        // `request_id` of this request: a late answer to an earlier one is
        // never taken for it.
        let pending = self
            .manager
            .ask(self.server, message)
            .map_err(|error| self.request_error(error))?;
        let answer = self.reply(pending).await?;
        if let ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) = answer
            && profile.user_id == user_id
        {
            Ok(profile)
        } else {
            Err(LinkError::NoResponse)
        }
    }
}

impl StorageLink for ManagerLink<'_> {
    async fn fetch_storage(&mut self) -> Result<StorageReport, LinkError> {
        let message = ClientMessage::Files(FileRequest::FetchStorage);
        self.answered_request(message, |message| {
            if let ServerMessage::Storage(report) = message {
                Some(report.clone())
            } else {
                None
            }
        })
        .await
    }

    async fn plan_cleanup(&mut self, target: CleanupTarget) -> Result<CleanupCount, LinkError> {
        let message = ClientMessage::Files(FileRequest::PlanCleanup { target });
        self.answered_request(message, |message| {
            if let ServerMessage::CleanupPlan(report) = message {
                cleanup_count(report, target)
            } else {
                None
            }
        })
        .await
    }

    async fn apply_cleanup(
        &mut self,
        target: CleanupAction,
        deletions: DeletionPolicy,
    ) -> Result<CleanupCount, LinkError> {
        let message = ClientMessage::Files(FileRequest::ApplyCleanup(ApplyCleanup {
            target,
            deletions,
        }));
        let target = CleanupTarget::from(target);
        self.answered_request(message, |message| {
            if let ServerMessage::CleanupApplied(report) = message {
                cleanup_count(report, target)
            } else {
                None
            }
        })
        .await
    }

    fn channel_name(&self, channel_id: ChannelId) -> Option<ChannelName> {
        let state = self.manager.state(self.server)?;
        state
            .channels()
            .iter()
            .find(|channel| channel.id == channel_id)
            .map(|channel| channel.name.clone())
    }
}

/// Count of a cleanup report, if it answers `target`: a report left over
/// from an earlier request (answered after its wait ran out) is not
/// taken for this one.
fn cleanup_count(report: &CleanupReport, target: CleanupTarget) -> Option<CleanupCount> {
    (report.target == target).then_some(report.count)
}

#[cfg(test)]
mod tests;
