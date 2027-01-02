//! What the server manager exposes: identifiers, events
//! tagged by server and voice frame channels.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use disvoice_protocol::{ChannelId, ErrorCode, ServerMessage};
use tokio::sync::{broadcast, mpsc, oneshot};

use super::policy::ConnectionStatus;
use crate::voice::{OutgoingFrame, VoiceFrame};

/// Identifier of a server added to the manager, specific to this launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerId(pub(crate) u32);

impl fmt::Display for ServerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "serveur {}", self.0)
    }
}

/// Event of a server.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerEvent {
    /// Server concerned.
    pub server: ServerId,
    /// What happened.
    pub kind: ServerEventKind,
}

/// Kind of a server event.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerEventKind {
    /// The connection changes state (F08).
    Status(ConnectionStatus),
    /// Connection (or reconnection) established: the server state has just been
    /// rebuilt from `welcome` (see `ServerManager::state`).
    Synchronized,
    /// Server message, already applied to its state (chat, presence...);
    /// boxed: a message is much larger than the other kinds.
    Message(Box<ServerMessage>),
    /// The voice transport of this server changes state.
    Voice(VoiceStatus),
}

/// Voice state on a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceStatus {
    /// Channel requested, WebRTC session being opened.
    Joining(ChannelId),
    /// WebRTC session established: audio flows.
    Connected(ChannelId),
    /// Session lost (connection, ICE or closure by the server): the
    /// channel will be rejoined as soon as possible.
    Interrupted(ChannelId),
    /// The session fails repeatedly while the connection to the server
    /// is alive: audio is probably unreachable (audio address announced by
    /// the server). Attempts continue in the background.
    Unreachable(ChannelId),
    /// No longer in any voice channel on this server.
    Left,
    /// The server refuses the channel (deleted, became text...): given up.
    Refused(ChannelId, ErrorCode),
}

/// Failure of a request made through the manager.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// Server unknown to the manager.
    #[error("unknown server")]
    UnknownServer,
    /// Not connected to this server for now (reconnection in progress).
    #[error("not connected")]
    NotConnected,
    /// The connection is not stopped: nothing to restart, or no longer for the
    /// reason that motivated the request.
    #[error("connection still active")]
    StillRunning,
    /// The connection was cut before the response.
    #[error("connection cut before the response")]
    Interrupted,
    /// Message reserved for the manager (authentication, voice): go
    /// through its dedicated methods.
    #[error("message handled by the manager")]
    Reserved,
    /// The request is inconsistent and was not sent (a profile picture
    /// announced for another target, or the reverse).
    #[error("inconsistent request, not sent")]
    Inconsistent,
    /// The request holds a value that this version read without knowing it
    /// (`Unknown`, F622): it has no written form, and was not sent.
    #[error("value unknown to this version, not sent")]
    UnknownValue,
    /// The server refused the request.
    #[error("refused by the server: {0:?}")]
    Rejected(ErrorCode),
}

/// Expected response to a request sent through
/// [`ServerManager::submit`](super::ServerManager::submit): resolves at
/// the `ack` or the server's refusal, without holding the manager.
#[derive(Debug)]
pub struct PendingRequest(pub(crate) oneshot::Receiver<Result<(), RequestError>>);

impl Future for PendingRequest {
    type Output = Result<(), RequestError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|answer| answer.unwrap_or(Err(RequestError::Interrupted)))
    }
}

/// Frame received on the active voice channel, with its server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerFrame {
    /// Server the frame comes from.
    pub server: ServerId,
    /// Frame from another participant, identified by their `UserId`, or of the
    /// music of the channel.
    pub frame: VoiceFrame,
}

/// Sending of encoded Opus frames to the active voice channel, whatever
/// its server. Cloneable, never blocks: without an active channel, the frame
/// is lost, as live audio would be.
#[derive(Debug, Clone)]
pub struct VoiceSender {
    frames: broadcast::Sender<OutgoingFrame>,
}

impl VoiceSender {
    pub(crate) fn new(frames: broadcast::Sender<OutgoingFrame>) -> Self {
        Self { frames }
    }

    /// Sends a frame to the active voice channel.
    pub fn send(&self, frame: OutgoingFrame) {
        // No server listening: nothing to do.
        let _ = self.frames.send(frame);
    }
}

/// Voice frame channels, to plug into the audio chain.
#[derive(Debug)]
pub struct VoiceIo {
    /// Frames to send.
    pub outgoing: VoiceSender,
    /// Frames received on the active channel: the voices, and the music.
    pub incoming: mpsc::Receiver<ServerFrame>,
}
