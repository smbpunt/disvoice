//! Thin layer around the [`ServerManager`]: read events, post and edit the
//! bot's messages in its channel, call the administration tools. Events
//! read during a request are kept in order, to go through the `run` filter
//! afterwards.

use std::collections::VecDeque;
use std::time::Duration;

use disvoice_client_core::admin_tools::{
    CleanupPreview, ConfigPreview, ManagerLink, Refusal, ToolCall, ToolReply, call_tool, execute,
    execute_confirmed, preview_cleanup, preview_config,
};
use disvoice_client_core::{
    PendingRequest, RequestError, ServerEvent, ServerEventKind, ServerId, ServerManager,
    ServerState,
};
use disvoice_protocol::{
    ChannelId, CleanupAction, ClientMessage, ConfigRevision, ConfigText, FileIds, MessageBody,
    MessageId, OutgoingContent, PublicKey, ScopeSettings, ServerMessage, SettingsEvent,
    SettingsRequest, SettingsScope, TextContent,
};
use serde_json::Value;
use tokio::time::Instant;

use crate::reply::split;

/// Maximum wait for what comes beside an `ack`: the echo of a message posted
/// by the bot, or the settings that it asked for.
const ANSWER_WAIT: Duration = Duration::from_secs(5);

/// The bot's connection to its server.
pub(crate) struct Session {
    manager: ServerManager,
    server: ServerId,
    key: PublicKey,
    channel: ChannelId,
    stash: VecDeque<ServerEvent>,
}

impl Session {
    pub(crate) fn new(
        manager: ServerManager,
        server: ServerId,
        key: PublicKey,
        channel: ChannelId,
    ) -> Self {
        Self {
            manager,
            server,
            key,
            channel,
            stash: VecDeque::new(),
        }
    }

    /// Identity of the bot.
    pub(crate) fn key(&self) -> PublicKey {
        self.key
    }

    /// Next event: first those kept during requests.
    pub(crate) async fn next_event(&mut self) -> Option<ServerEvent> {
        match self.stash.pop_front() {
            Some(event) => Some(event),
            None => self.manager.next_event().await,
        }
    }

    /// Kept event, if any.
    pub(crate) fn stashed(&mut self) -> Option<ServerEvent> {
        self.stash.pop_front()
    }

    /// Reads an event from the manager and keeps it for later; false if
    /// the manager is closed.
    pub(crate) async fn keep_next(&mut self) -> bool {
        match self.manager.next_event().await {
            Some(event) => {
                self.stash.push_back(event);
                true
            }
            None => false,
        }
    }

    /// Server state, once connected.
    pub(crate) fn state(&self) -> Option<&ServerState> {
        self.manager.state(self.server)
    }

    /// Settings of the bot's channel, as the admins read them (F611).
    pub(crate) async fn channel_settings(&mut self) -> Result<Box<ScopeSettings>, RequestError> {
        let channel_id = self.channel;
        let scope = SettingsScope::Channel { channel_id };
        let request = ClientMessage::Settings(SettingsRequest::FetchSettings { scope });
        // They may arrive before the `ack`, like the echo of a message.
        let mut seen = self.stash.len();
        let pending = self.manager.submit(self.server, request)?;
        self.answer(pending).await?;
        let deadline = Instant::now() + ANSWER_WAIT;
        loop {
            let mut kept = self.stash.iter().skip(seen);
            if let Some(settings) = kept.find_map(|event| settings_in(event, scope)) {
                return Ok(settings);
            }
            seen = self.stash.len();
            match tokio::time::timeout_at(deadline, self.keep_next()).await {
                Ok(true) => {}
                Ok(false) | Err(_) => return Err(RequestError::Interrupted),
            }
        }
    }

    /// Posts `text` (at most 2,000 characters, non-empty) and returns the
    /// message identifier.
    pub(crate) async fn post(&mut self, text: &str) -> Option<MessageId> {
        let body = self.body(text)?;
        let message = ClientMessage::SendMessage {
            channel_id: self.channel,
            content: OutgoingContent::text(body.clone()),
            reply_to: None,
        };
        // The echo may arrive before the `ack`: it is looked for in what is
        // kept from now on.
        let start = self.stash.len();
        if !self.request(message).await {
            return None;
        }
        self.echo(&body, start).await
    }

    /// Posts a text of any length, as several messages.
    pub(crate) async fn post_all(&mut self, text: &str) {
        for piece in split(text) {
            self.post(&piece).await;
        }
    }

    /// Replaces the text of a bot message.
    pub(crate) async fn edit(&mut self, message_id: MessageId, text: &str) {
        if let Some(body) = self.body(text) {
            self.request(ClientMessage::EditMessage {
                message_id,
                body: Some(body),
                remove_attachments: FileIds::default(),
            })
            .await;
        }
    }

    /// Executes a validated tool call, on the engine shared with the MCP.
    pub(crate) async fn execute(&mut self, call: ToolCall) -> ToolReply {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let reply = execute(&mut link, call).await;
        self.stash.extend(link.into_seen());
        reply
    }

    /// Plan of a configuration, told to the admins before a confirmation.
    pub(crate) async fn preview_config(
        &mut self,
        toml: ConfigText,
        base_revision: ConfigRevision,
    ) -> Result<ConfigPreview, Refusal> {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let preview = preview_config(&mut link, toml, base_revision).await;
        self.stash.extend(link.into_seen());
        preview
    }

    /// What a cleanup would remove, told to the admins before and at a
    /// confirmation.
    pub(crate) async fn preview_cleanup(
        &mut self,
        target: CleanupAction,
    ) -> Result<CleanupPreview, Refusal> {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let preview = preview_cleanup(&mut link, target).await;
        self.stash.extend(link.into_seen());
        preview
    }

    /// Executes a call an admin confirmed; a refusal is told to the admins.
    pub(crate) async fn execute_confirmed(&mut self, call: ToolCall) -> Result<String, Refusal> {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let result = execute_confirmed(&mut link, call).await;
        self.stash.extend(link.into_seen());
        result
    }

    /// Validates then executes a tool call received from the LLM.
    pub(crate) async fn call_tool(&mut self, name: &str, arguments: Value) -> ToolReply {
        let mut link = ManagerLink::new(&mut self.manager, self.server, self.key);
        let reply = call_tool(&mut link, name, arguments).await;
        self.stash.extend(link.into_seen());
        reply
    }

    /// Closes the connection.
    pub(crate) async fn shutdown(self) {
        self.manager.shutdown().await;
    }

    fn body(&self, text: &str) -> Option<MessageBody> {
        match MessageBody::new(text) {
            Ok(body) => Some(body),
            Err(error) => {
                tracing::warn!("bot message not sent: {error}");
                None
            }
        }
    }

    /// Sends a request and waits for its `ack`, keeping the events.
    async fn request(&mut self, message: ClientMessage) -> bool {
        let pending = match self.manager.submit(self.server, message) {
            Ok(pending) => pending,
            Err(error) => {
                tracing::warn!("bot request not sent: {error}");
                return false;
            }
        };
        match self.answer(pending).await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!("bot request refused: {error}");
                false
            }
        }
    }

    async fn answer(&mut self, mut pending: PendingRequest) -> Result<(), RequestError> {
        loop {
            tokio::select! {
                biased;
                answer = &mut pending => return answer,
                kept = self.keep_next() => if !kept {
                    return Err(RequestError::Interrupted);
                },
            }
        }
    }

    /// Identifier of the message the bot just posted, read from its
    /// `message_created` echo (kept for `run`, which retains it).
    async fn echo(&mut self, body: &MessageBody, start: usize) -> Option<MessageId> {
        let me = self.state()?.user_id();
        let deadline = Instant::now() + ANSWER_WAIT;
        let mut seen = start;
        loop {
            let found = self
                .stash
                .iter()
                .skip(seen)
                .find_map(|event| match &event.kind {
                    ServerEventKind::Message(message) => {
                        let ServerMessage::MessageCreated { message } = &**message else {
                            return None;
                        };
                        let echo = message.author_id == me
                            && message.channel_id == self.channel
                            && message.content.as_text().and_then(TextContent::body) == Some(body);
                        echo.then_some(message.id)
                    }
                    ServerEventKind::Status(_)
                    | ServerEventKind::Synchronized
                    | ServerEventKind::Voice(_) => None,
                });
            if found.is_some() {
                return found;
            }
            seen = self.stash.len();
            match tokio::time::timeout_at(deadline, self.keep_next()).await {
                Ok(true) => {}
                Ok(false) | Err(_) => {
                    tracing::warn!("bot message posted without an echo from the server");
                    return None;
                }
            }
        }
    }
}

/// The settings of `scope` that this event carries, if any.
fn settings_in(event: &ServerEvent, scope: SettingsScope) -> Option<Box<ScopeSettings>> {
    let ServerEventKind::Message(message) = &event.kind else {
        return None;
    };
    let ServerMessage::Settings(event) = &**message else {
        return None;
    };
    match event {
        SettingsEvent::Settings {
            scope: told,
            settings,
        } => (*told == scope).then(|| settings.clone()),
        SettingsEvent::SettingsChanged | SettingsEvent::AccessExplained { .. } => None,
    }
}
