//! Bot loop around the [`ServerManager`]: each event first goes through
//! the channel and role filter (F92), then updates the conversation,
//! handles a confirmation or requests an LLM turn.
//!
//! The bot decides no right: the authors' role comes from the server,
//! and each tool is allowed or refused by the server.

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_client_core::admin_tools::stop_reason;
use disvoice_client_core::{
    ConnectRequest, ConnectionStatus, Identity, KnownServers, ManagerOptions, RequestError, Role,
    ServerEvent, ServerEventKind, ServerManager,
};
use disvoice_protocol::{
    ChannelAction, ChannelId, ChatMessage, ErrorCode, ScopeSettings, ServerMessage, UserId,
};

use crate::config::{ApiKey, Limits};
use crate::confirm::{Answer, Confirmations};
use crate::conversation::{Conversation, Reading, Speaker};
use crate::limiter::RequestLimiter;
use crate::llm::LlmProvider;
use crate::session::Session;

mod heard;

pub(crate) use heard::{Heard, heard_event};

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
    /// Not connected yet, or settings of the channel not read yet.
    Waiting,
    /// Only the admins see the channel (F604).
    Ready,
    /// Some role besides the admins sees the channel: the bot refuses to serve.
    NotReserved,
    /// Channel not found (deleted, or non-admin bot that cannot see it).
    Missing,
}

/// Whether the channel, which the bot sees, is served: the server tells who
/// sees it, to an admin only. A bot that is not one and sees it is not alone.
pub(crate) fn gate(settings: Result<&ScopeSettings, &RequestError>) -> Gate {
    match settings {
        Ok(settings) => {
            let mut lists = settings.allowed.as_slice().iter();
            let view = lists.find(|list| list.action == ChannelAction::View);
            if view.is_some_and(|view| view.roles.state.value().as_slice().is_empty()) {
                Gate::Ready
            } else {
                Gate::NotReserved
            }
        }
        Err(RequestError::Rejected(ErrorCode::Forbidden)) => Gate::NotReserved,
        Err(_) => Gate::Waiting,
    }
}

/// Wait before the settings of the channel are asked again.
const SETTINGS_RETRY: Duration = Duration::from_secs(5);

/// When the settings are to be asked again: after an answer that did not come,
/// which would otherwise leave the bot silent until the next change.
pub(crate) fn next_read(gate: Gate, now: Instant) -> Option<Instant> {
    match gate {
        Gate::Waiting => Some(now + SETTINGS_RETRY),
        Gate::Ready | Gate::NotReserved | Gate::Missing => None,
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
    /// Message from an admin.
    FromAdmin,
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
        Some(Role::Admin) => Incoming::FromAdmin,
        Some(Role::Member) | None => Incoming::NotAdmin,
    }
}

/// An admin's message, heard: it enters the context with its files read by
/// their name (F261), and only its displayed text can be a confirmation,
/// never the name of a file.
pub(crate) fn heard(
    conversation: &mut Conversation,
    confirmations: &mut Confirmations,
    message: &ChatMessage,
    reading: &impl Reading,
    now: Instant,
) -> Answer {
    // The note of a playback says nothing to the bot (F540).
    let Some(content) = message.content.as_text() else {
        return Answer::NotACommand;
    };
    conversation.record(Speaker::Admin, message);
    confirmations.answer(&reading.body(content), now)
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
    /// When to read the gate again without waiting for a change.
    pub(crate) next_read: Option<Instant>,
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
        next_read: None,
        turn_wanted: false,
    };
    let result = bot.serve(shutdown).await;
    bot.session.shutdown().await;
    result
}

/// Waits until `instant`; forever without one.
async fn at(instant: Option<Instant>) {
    match instant {
        Some(instant) => tokio::time::sleep_until(instant.into()).await,
        None => std::future::pending().await,
    }
}

impl<P: LlmProvider> Bot<P> {
    async fn serve(&mut self, shutdown: impl Future<Output = ()>) -> anyhow::Result<()> {
        tokio::pin!(shutdown);
        loop {
            let event = tokio::select! {
                () = &mut shutdown => return Ok(()),
                () = at(self.next_read) => None,
                event = self.session.next_event() => match event {
                    Some(event) => Some(event),
                    None => return Ok(()),
                },
            };
            match event {
                Some(event) => self.handle(event).await?,
                None => self.refresh_gate().await,
            }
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
                let why = stop_reason(&reason, self.session.key());
                anyhow::bail!("connexion au serveur arrêtée : {why}")
            }
            ServerEventKind::Status(status) => tracing::info!("server connection: {status:?}"),
            ServerEventKind::Synchronized => self.refresh_gate().await,
            ServerEventKind::Voice(_) => {}
            ServerEventKind::Message(message) => self.on_message(*message).await,
        }
        Ok(())
    }

    async fn on_message(&mut self, message: ServerMessage) {
        let ours = |channel_id: ChannelId| channel_id == self.channel;
        match heard_event(message) {
            Heard::Created(message) => self.on_created(&message).await,
            Heard::Edited(message) if ours(message.channel_id) => {
                self.conversation.edited(&message);
            }
            Heard::Deleted(channel_id, message_id) if ours(channel_id) => {
                self.conversation.deleted(message_id);
            }
            Heard::Reset(channel_id) if ours(channel_id) => self.conversation.clear(),
            Heard::Renamed(user_id, nickname) => self.conversation.renamed(user_id, &nickname),
            Heard::Layout => self.refresh_gate().await,
            Heard::Edited(_) | Heard::Deleted(..) | Heard::Reset(_) | Heard::Ignored => {}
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
            .map(|user| Role::of(&user.standing));
        let incoming = classify(message, self.channel, self.gate, state.user_id(), role);
        match incoming {
            Incoming::OtherChannel | Incoming::ChannelClosed => {}
            Incoming::NotAdmin => {
                tracing::info!(
                    "message from {} ignored: not admin",
                    state.author_nickname(message)
                )
            }
            Incoming::FromBot => self.conversation.record(Speaker::Bot, message),
            Incoming::FromAdmin => {
                let answer = heard(
                    &mut self.conversation,
                    &mut self.confirmations,
                    message,
                    state,
                    Instant::now(),
                );
                self.on_admin(answer).await;
            }
        }
    }

    /// Admin message: a confirmation is handled by the bot's code, without
    /// the LLM; any other message requests a turn.
    async fn on_admin(&mut self, answer: Answer) {
        match answer {
            Answer::NotACommand => self.turn_wanted = true,
            Answer::Confirmed(proposal) => self.on_confirmed(proposal).await,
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
        self.next_read = None;
        let Some(state) = self.session.state() else {
            return;
        };
        let sees = |known: &disvoice_protocol::ChannelInfo| known.id == self.channel;
        let gate = if state.channels().iter().any(sees) {
            gate(self.session.channel_settings().await.as_deref())
        } else {
            Gate::Missing
        };
        self.next_read = next_read(gate, Instant::now());
        if gate == self.gate {
            return;
        }
        self.gate = gate;
        let channel = self.channel;
        match gate {
            Gate::Waiting => tracing::warn!("settings of channel {channel} not read: no answer"),
            Gate::Ready => tracing::info!("channel {channel} reserved to admins: the bot answers"),
            Gate::Missing => tracing::error!(
                "channel {channel} not found: check server.channel_id, and that the bot's key \
                 is declared admin (a reserved channel is invisible to members)"
            ),
            Gate::NotReserved => {
                tracing::error!(
                    "channel {channel} not reserved to admins: the bot refuses to serve until \
                     only they see it"
                );
                self.session
                    .post(
                        "Je ne réponds pas dans ce canal : il n'est pas réservé aux admins. \
                         Régler « Voir et rejoindre » sur « Admin seulement » pour que je serve.",
                    )
                    .await;
            }
        }
    }
}

#[cfg(test)]
mod tests;
