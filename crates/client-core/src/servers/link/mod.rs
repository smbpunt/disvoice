//! Connection to a server, held by a task: connection, automatic
//! reconnection (F08) and return to the last voice channel. The task receives
//! its orders from the manager and returns its events to it by messages.

mod announced;
mod online;
#[cfg(test)]
mod probe;
mod route;
mod voice;

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, SelfVoice, ServerAccess, ServerMessage, ServerPassword, Status,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::backoff::{Jitter, ReconnectPolicy};
use super::events::{RequestError, ServerFrame, ServerId, VoiceStatus};
use super::policy::{ConnectionStatus, Decision, Interruption, StopReason, decide};
use crate::connection::{ConnectError, ConnectRequest, Connection, Welcome, connect_pinned};
use crate::cut::{CutRequests, CutTicket};
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::inbox::let_go;
use crate::voice::OutgoingFrame;
use announced::Announced;
#[cfg(test)]
pub(crate) use probe::SentProbe;

/// Monitoring of a silent connection (network cut without closing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keepalive {
    /// Intervalle entre deux pings WebSocket.
    pub interval: Duration,
    /// Server silence beyond which the connection is judged lost.
    pub timeout: Duration,
}

impl Default for Keepalive {
    /// One ping every 10 s, cut after 30 s of silence.
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(10),
            timeout: Duration::from_secs(30),
        }
    }
}

/// Manager order to a connection.
pub(crate) enum LinkCommand {
    /// Join this voice channel (and come back to it after a cut).
    JoinVoice(ChannelId),
    /// Leave voice.
    LeaveVoice,
    /// Send a request and return the server's response.
    Request {
        message: ClientMessage,
        reply: oneshot::Sender<Result<(), RequestError>>,
    },
    /// Send a `begin_upload` and return the upload of its `upload_ready`.
    #[cfg_attr(not(feature = "share"), allow(dead_code, reason = "sent by `app`"))]
    BeginUpload {
        message: ClientMessage,
        reply: oneshot::Sender<Result<disvoice_protocol::UploadId, RequestError>>,
    },
    /// Send a request answered to its sender alone (`storage`,
    /// `cleanup_plan`, `cleanup_applied`, `gifs`) and return that answer.
    #[cfg_attr(not(feature = "share"), allow(dead_code, reason = "sent by `app`"))]
    Ask {
        message: ClientMessage,
        reply: oneshot::Sender<Result<ServerMessage, RequestError>>,
    },
    /// Send an offer of the `screen` session and return the identifier of
    /// its request: its response (`ack`, `error`, `sdp_answer`) arrives as
    /// an event, for the share chain.
    #[cfg(feature = "share")]
    Signal {
        message: ClientMessage,
        sent: oneshot::Sender<Result<disvoice_protocol::RequestId, RequestError>>,
    },
    /// Disconnect and stop the task.
    Stop,
}

/// Event of a connection for the manager.
pub(crate) enum LinkEvent {
    Status(ConnectionStatus),
    /// Connection established: full server state, certificate presented and
    /// local address towards the server (for WebRTC sessions).
    Welcome {
        welcome: Box<Welcome>,
        fingerprint: Fingerprint,
        /// Falls when this session ends (file transfers).
        life: super::files::SessionLife,
        #[cfg(feature = "share")]
        local_ip: Option<std::net::IpAddr>,
    },
    Message(Box<ServerMessage>),
    Voice(VoiceStatus),
    /// This client's `set_server_password` accepted (F133): the connection
    /// now sends this password (`None`: public server).
    PasswordSet(Option<ServerPassword>),
    /// The previous message cuts my microphone (F447): ends the announcement
    /// of the cut. The manager drops it when the reader asks for the event
    /// after that message, whose effects are then settled.
    Settled(#[expect(dead_code, reason = "only its end matters")] CutTicket),
}

/// Dependencies common to all connections.
#[derive(Clone)]
pub(crate) struct LinkShared {
    pub(crate) identity: Arc<Identity>,
    pub(crate) reconnect: ReconnectPolicy,
    pub(crate) keepalive: Keepalive,
    pub(crate) jitter: Arc<dyn Jitter>,
    pub(crate) events: mpsc::UnboundedSender<(ServerId, LinkEvent)>,
    pub(crate) frames_in: mpsc::Sender<ServerFrame>,
    pub(crate) frames_out: broadcast::Sender<OutgoingFrame>,
    /// Server whose voice channel is active (F07): only it sends and returns
    /// frames.
    pub(crate) active: watch::Receiver<Option<ServerId>>,
    /// Microphone and headset chosen (F140), announced to the server.
    pub(crate) self_voice: watch::Receiver<SelfVoice>,
    /// Status of the moment (F287), sent in `auth` and by `set_status`.
    pub(crate) status: watch::Receiver<Status>,
    /// Where a cut by an admin is announced as soon as it is received.
    pub(crate) cuts: CutRequests,
    /// Record of what is sent.
    #[cfg(test)]
    pub(crate) probe: SentProbe,
}

/// Manager's access to a connection.
pub(crate) struct LinkHandle {
    commands: mpsc::UnboundedSender<LinkCommand>,
    task: JoinHandle<()>,
}

impl LinkHandle {
    /// Passes an order; `false` if the task has ended.
    pub(crate) fn send(&self, command: LinkCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    /// Stops the connection and waits for the task to end.
    pub(crate) async fn stop(self) {
        let _ = self.commands.send(LinkCommand::Stop);
        if let Err(error) = self.task.await {
            tracing::warn!("connection stopped: {error}");
        }
    }
}

/// Starts the task of a connection.
pub(crate) fn spawn(
    id: ServerId,
    request: ConnectRequest,
    pinned: Option<Fingerprint>,
    shared: LinkShared,
) -> LinkHandle {
    let (commands, receiver) = mpsc::unbounded_channel();
    let link = Link {
        id,
        request,
        pinned,
        frames_out: shared.frames_out.subscribe(),
        shared,
        commands: receiver,
        desired_voice: None,
        announced_status: Announced::in_auth(Status::Online),
    };
    LinkHandle {
        commands,
        task: tokio::spawn(link.run()),
    }
}

/// What follows after an order received outside a connection.
enum Flow {
    Continue,
    Stop,
}

/// State of the task, from one connection to the next.
struct Link {
    id: ServerId,
    request: ConnectRequest,
    /// Pinned fingerprint: a different certificate stops everything.
    pinned: Option<Fingerprint>,
    shared: LinkShared,
    commands: mpsc::UnboundedReceiver<LinkCommand>,
    frames_out: broadcast::Receiver<OutgoingFrame>,
    /// Last voice channel requested, rejoined after each reconnection (F08).
    desired_voice: Option<ChannelId>,
    /// Status sent to the server for the current session, in `auth` or by
    /// the last `set_status` (F287).
    announced_status: Announced,
}

impl Link {
    async fn run(mut self) {
        let reason = self.keep_connected().await;
        self.emit(LinkEvent::Status(ConnectionStatus::Stopped(reason)));
        let_go(self.commands).await;
    }

    /// Connects, again after each cut, until it must stop.
    async fn keep_connected(&mut self) -> StopReason {
        self.emit(LinkEvent::Status(ConnectionStatus::Connecting));
        let mut attempt = 0;
        loop {
            let interruption = match self.connect().await {
                None => return StopReason::Removed,
                Some(Ok(connection)) => {
                    attempt = 0;
                    match online::run(self, connection).await {
                        Some(interruption) => interruption,
                        None => return StopReason::Removed,
                    }
                }
                Some(Err(error)) => Interruption::from(&error),
            };
            match decide(&interruption) {
                Decision::Stop(reason) => return reason,
                Decision::Retry { at_least, cause } => {
                    attempt += 1;
                    let jitter = self.shared.jitter.sample();
                    let retry_in = self.shared.reconnect.delay(attempt, jitter, at_least);
                    let status = ConnectionStatus::Reconnecting {
                        attempt,
                        retry_in,
                        cause,
                    };
                    self.emit(LinkEvent::Status(status));
                    if !self.wait(retry_in).await {
                        return StopReason::Removed;
                    }
                }
            }
        }
    }

    /// One connection attempt; `None` if stopping is requested meanwhile.
    async fn connect(&mut self) -> Option<Result<Connection, ConnectError>> {
        let identity = Arc::clone(&self.shared.identity);
        let request = self.request.clone();
        let pinned = self.pinned;
        // The status of the moment, so that an Invisible member never looks
        // online while reconnecting (F287); a change during the connection
        // is caught up once online.
        let status = *self.shared.status.borrow();
        self.announced_status = Announced::in_auth(status);
        let connecting = async move { connect_pinned(&request, &identity, pinned, status).await };
        tokio::pin!(connecting);
        loop {
            tokio::select! {
                result = &mut connecting => return Some(result),
                command = self.commands.recv() => {
                    if let Flow::Stop = self.offline_command(command) {
                        return None;
                    }
                }
            }
        }
    }

    /// Waits before the next try; `false` if stopping is requested.
    async fn wait(&mut self, delay: Duration) -> bool {
        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => return true,
                command = self.commands.recv() => {
                    if let Flow::Stop = self.offline_command(command) {
                        return false;
                    }
                }
            }
        }
    }

    /// Order received without a connection: the wanted voice channel is kept for
    /// the reconnection, requests are refused.
    fn offline_command(&mut self, command: Option<LinkCommand>) -> Flow {
        match command {
            None | Some(LinkCommand::Stop) => return Flow::Stop,
            Some(LinkCommand::JoinVoice(channel)) => self.desired_voice = Some(channel),
            Some(LinkCommand::LeaveVoice) => {
                if self.desired_voice.take().is_some() {
                    self.emit(LinkEvent::Voice(VoiceStatus::Left));
                }
            }
            Some(LinkCommand::Request { reply, .. }) => {
                let _ = reply.send(Err(RequestError::NotConnected));
            }
            Some(LinkCommand::BeginUpload { reply, .. }) => {
                let _ = reply.send(Err(RequestError::NotConnected));
            }
            Some(LinkCommand::Ask { reply, .. }) => {
                let _ = reply.send(Err(RequestError::NotConnected));
            }
            #[cfg(feature = "share")]
            Some(LinkCommand::Signal { sent, .. }) => {
                let _ = sent.send(Err(RequestError::NotConnected));
            }
        }
        Flow::Continue
    }

    fn emit(&self, event: LinkEvent) {
        // Manager closed: nobody is listening any more.
        let _ = self.shared.events.send((self.id, event));
    }

    /// Server access read at connection or announced: a public server no longer
    /// receives a password, neither now nor at reconnections
    /// (F132).
    fn follow_access(&mut self, access: ServerAccess) {
        if access == ServerAccess::Public {
            self.request.password = None;
        }
    }

    /// This client's `set_server_password` accepted (F133): the new
    /// password is used for reconnections, and the manager keeps it.
    fn password_set(&mut self, password: Option<ServerPassword>) {
        self.request.password = password.clone();
        self.emit(LinkEvent::PasswordSet(password));
    }

    /// Is this server's voice channel the active channel (F07)?
    fn is_active(&self) -> bool {
        *self.shared.active.borrow() == Some(self.id)
    }
}
