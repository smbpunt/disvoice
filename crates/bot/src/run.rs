//! Bot loop around the [`ServerManager`]: each event first goes through
//! the channel and role filter (F92), then updates the conversation,
//! handles a confirmation or requests an LLM turn.
//!
//! The bot decides no right: the authors' role comes from the server,
//! and each tool is allowed or refused by the server.

use std::future::Future;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Context;
use disvoice_client_core::admin_tools::ToolReply;
use disvoice_client_core::{
    ConnectRequest, ConnectionStatus, Identity, KnownServers, ManagerOptions, ServerEvent,
    ServerEventKind, ServerManager, ServerState,
};
use disvoice_protocol::{ChannelAudience, ChannelId, ChatMessage, Role, ServerMessage, UserId};

use crate::config::{ApiKey, Limits};
use crate::confirm::{Answer, Confirmations};
use crate::conversation::{Conversation, Speaker};
use crate::limiter::RequestLimiter;
use crate::llm::LlmProvider;
use crate::session::Session;

/// What is needed to start the bot.
pub struct BotSetup {
    /// Dedicated identity of the bot.
    pub identity: Identity,
    /// Pinned certificates.
    pub known: KnownServers,
    /// Server, nickname, password.
    pub request: ConnectRequest,
    /// Only channel read.
    pub channel: ChannelId,
    /// Guardrails.
    pub limits: Limits,
    /// API key, to mask it in error messages.
    pub api_key: Option<ApiKey>,
}

/// Can the bot's channel be served?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    /// Not connected yet.
    Waiting,
    /// Channel visible and reserved to admins.
    Ready,
    /// Channel open to everyone: the bot refuses to serve.
    NotReserved,
    /// Channel not found (deleted, or non-admin bot that cannot see it).
    Missing,
}

/// Channel state as seen in the server state.
pub(crate) fn gate(state: &ServerState, channel: ChannelId) -> Gate {
    match state.channel_audience(channel) {
        Some(ChannelAudience::Admins) => Gate::Ready,
        Some(ChannelAudience::Everyone) => Gate::NotReserved,
        None => Gate::Missing,
    }
}

/// What a received message is, for the bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Incoming {
    /// Other channel: never read.
    OtherChannel,
    /// Channel not served (not reserved to admins, not found).
    ChannelClosed,
    /// Author who is not admin according to the server.
    NotAdmin,
    /// Message from the bot itself.
    FromBot,
    /// Message from an admin, with their nickname.
    FromAdmin(String),
}

/// Channel and role filter: runs before everything else. `author_role`
/// is the role announced by the server (`None`: unknown author).
pub(crate) fn classify(
    message: &ChatMessage,
    channel: ChannelId,
    gate: Gate,
    me: UserId,
    author_role: Option<Role>,
) -> Incoming {
    if message.channel_id != channel {
        return Incoming::OtherChannel;
    }
    match gate {
        Gate::Ready => {}
        Gate::Waiting | Gate::NotReserved | Gate::Missing => return Incoming::ChannelClosed,
    }
    if message.author_id == me {
        return Incoming::FromBot;
    }
    match author_role {
        Some(Role::Admin) => Incoming::FromAdmin(message.author_nickname.as_str().to_owned()),
        Some(Role::Member) | None => Incoming::NotAdmin,
    }
}

/// The bot: its connection, its provider and its memory.
pub(crate) struct Bot<P> {
    pub(crate) session: Session,
    pub(crate) provider: P,
    pub(crate) channel: ChannelId,
    pub(crate) conversation: Conversation,
    pub(crate) confirmations: Confirmations,
    pub(crate) limiter: RequestLimiter,
    pub(crate) api_key: Option<ApiKey>,
    pub(crate) gate: Gate,
    pub(crate) turn_wanted: bool,
}

/// Runs the bot until `shutdown`, or until the server stops the
/// connection for good (kick, ban...).
pub async fn run<P: LlmProvider>(
    setup: BotSetup,
    provider: P,
    shutdown: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    let key = setup.identity.public_key();
    let options = ManagerOptions::default();
    // The bot never joins voice: frames are ignored.
    let (mut manager, _voice) = ServerManager::new(Arc::new(setup.identity), setup.known, options);
    let server = manager
        .add_server(setup.request)
        .context("ajout du serveur au gestionnaire")?;
    let mut bot = Bot {
        session: Session::new(manager, server, key, setup.channel),
        provider,
        channel: setup.channel,
        conversation: Conversation::new(setup.limits.context),
        confirmations: Confirmations::new(setup.limits.confirmation),
        limiter: RequestLimiter::new(setup.limits.requests_per_minute),
        api_key: setup.api_key,
        gate: Gate::Waiting,
        turn_wanted: false,
    };
    let result = bot.serve(shutdown).await;
    bot.session.shutdown().await;
    result
}

impl<P: LlmProvider> Bot<P> {
    async fn serve(&mut self, shutdown: impl Future<Output = ()>) -> anyhow::Result<()> {
        tokio::pin!(shutdown);
        loop {
            let event = tokio::select! {
                () = &mut shutdown => return Ok(()),
                event = self.session.next_event() => event,
            };
            let Some(event) = event else {
                return Ok(());
            };
            self.handle(event).await?;
            // A turn reads the server while it waits for the LLM: what it
            // kept then goes through the same filter.
            while let Some(event) = self.session.stashed() {
                self.handle(event).await?;
            }
            while self.turn_wanted {
                self.turn().await;
                while let Some(event) = self.session.stashed() {
                    self.handle(event).await?;
                }
            }
        }
    }

    async fn handle(&mut self, event: ServerEvent) -> anyhow::Result<()> {
        match event.kind {
            ServerEventKind::Status(ConnectionStatus::Stopped(reason)) => {
                anyhow::bail!("connexion au serveur arrêtée : {reason:?}")
            }
            ServerEventKind::Status(status) => tracing::info!("server connection: {status:?}"),
            ServerEventKind::Synchronized => self.refresh_gate().await,
            ServerEventKind::Voice(_) => {}
            ServerEventKind::Message(message) => self.on_message(message).await,
        }
        Ok(())
    }

    async fn on_message(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::MessageCreated { message } => self.on_created(&message).await,
            ServerMessage::MessageEdited { message } if message.channel_id == self.channel => {
                self.conversation.edited(message.id, message.content.body_text());
            }
            ServerMessage::MessageDeleted {
                channel_id,
                message_id,
            } if channel_id == self.channel => self.conversation.deleted(message_id),
            ServerMessage::LayoutChanged { .. } | ServerMessage::ViewRefreshed { .. } => {
                self.refresh_gate().await;
            }
            ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Error { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::RoleChanged { .. }
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::DefaultBitrateChanged { .. }
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SdpOffer { .. }
            | ServerMessage::SdpAnswer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::History { .. }
            // The bot reads only messages, as plain text: reactions,
            // pins and search do not concern it.
            | ServerMessage::ReactionChanged { .. }
            | ServerMessage::ReactionCleared { .. }
            | ServerMessage::Reactors { .. }
            | ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::Pins { .. }
            | ServerMessage::SearchResults { .. }
            | ServerMessage::Config { .. }
            | ServerMessage::ConfigPlan { .. }
            | ServerMessage::ConfigApplied { .. }
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::FileLimitsChanged { .. }
            | ServerMessage::GifLibraryChanged { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. }
            | ServerMessage::HistoryReset { .. }
            | ServerMessage::StorageAlert { .. }
            | ServerMessage::ServerMuteChanged { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ShareStarted { .. }
            | ServerMessage::ShareStopped { .. }
            | ServerMessage::ShareBitrateChanged { .. } => {}
        }
    }

    async fn on_created(&mut self, message: &ChatMessage) {
        let Some(state) = self.session.state() else {
            return;
        };
        let role = state
            .users()
            .iter()
            .find(|user| user.user_id == message.author_id)
            .map(|user| user.role);
        let incoming = classify(message, self.channel, self.gate, state.user_id(), role);
        let text = message.content.body_text();
        match incoming {
            Incoming::OtherChannel | Incoming::ChannelClosed => {}
            Incoming::NotAdmin => {
                tracing::info!(
                    "message from {} ignored: not admin",
                    message.author_nickname
                )
            }
            Incoming::FromBot => self.conversation.record(message.id, Speaker::Bot, text),
            Incoming::FromAdmin(nickname) => {
                self.conversation
                    .record(message.id, Speaker::Admin(nickname), text);
                self.on_admin(text).await;
            }
        }
    }

    /// Admin message: a confirmation is handled by the bot's code, without
    /// the LLM; any other message requests a turn.
    async fn on_admin(&mut self, text: &str) {
        match self.confirmations.answer(text, Instant::now()) {
            Answer::NotACommand => self.turn_wanted = true,
            Answer::Confirmed(call) => {
                let reply = self.session.execute(call).await;
                let text = match &reply {
                    ToolReply::Done(text) => format!("Confirmé et exécuté : {text}"),
                    ToolReply::Refused(text) => format!("Confirmé, mais refusé : {text}"),
                };
                self.session.post_all(&text).await;
            }
            Answer::Unknown => {
                self.session
                    .post("Code de confirmation inconnu : rien n'a été fait.")
                    .await;
            }
            Answer::Expired => {
                self.session
                    .post("Code de confirmation expiré : rien n'a été fait. Redemander l'action.")
                    .await;
            }
        }
    }

    /// Rereads the channel state and explains any change.
    async fn refresh_gate(&mut self) {
        let Some(state) = self.session.state() else {
            return;
        };
        let gate = gate(state, self.channel);
        if gate == self.gate {
            return;
        }
        self.gate = gate;
        let channel = self.channel;
        match gate {
            Gate::Waiting => {}
            Gate::Ready => tracing::info!("channel {channel} reserved to admins: the bot answers"),
            Gate::Missing => tracing::error!(
                "channel {channel} not found: check server.channel_id, and that the bot's key \
                 is declared admin (a reserved channel is invisible to members)"
            ),
            Gate::NotReserved => {
                tracing::error!(
                    "channel {channel} open to everyone: the bot refuses to serve until it is \
                     reserved to admins"
                );
                self.session
                    .post(
                        "Je ne réponds pas dans ce canal : il n'est pas réservé aux admins. \
                         Le régler sur « réservé aux admins » pour que je serve.",
                    )
                    .await;
            }
        }
    }
}

#[cfg(test)]
mod tests;
