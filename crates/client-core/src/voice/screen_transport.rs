//! Client `screen` session (F117, F120, F122): a second str0m `Rtc`, on
//! its own UDP socket (the server routes the first STUN of an address by
//! its `ufrag`, one socket per session), in its own task. It carries the
//! outgoing share (H.264 video 108 and its RTX 109, stereo Opus sound) and the one
//! being watched (a receiving video track and a receiving audio track, fixed:
//! the server changes their source without renegotiating).
//!
//! All offers come from the client (`docs/PROTOCOL.md`, "`screen`
//! session"): a track added while an offer awaits its answer
//! goes in the next offer, sent with that answer. An offer refused
//! by the server is cancelled: the next one goes out (rules in
//! [`tracks::Negotiation`]).
//!
//! Dropped without [`ScreenSession::close`], the session stops anyway:
//! the task is interrupted, which closes the socket and drops the `Rtc` (with no
//! DTLS end); the encoding and decoding threads see the session closed
//! and stop.
//!
//! The decisions (key frame requested, frame to decode) come from
//! [`crate::media::share`]; the task only applies them. The
//! encoding thread and the decoding thread never wait for it: they pass it
//! commands without waiting, and it answers them through atomics and a
//! bounded queue.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Duration;

use disvoice_protocol::OfferedTrack;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::{IncomingFrame, OutgoingFrame, VoiceError};
use crate::media::EncodedFrame;

mod tracks;
mod transport;

pub(crate) use tracks::ScreenTracks;
use transport::Transport;

/// Pending commands: one second of frames and sound.
const COMMAND_CAPACITY: usize = 128;

/// What the session tells the encoding thread, lock-free.
#[derive(Debug, Default)]
pub(crate) struct SenderSignals {
    /// Session established and outgoing video track negotiated: before that, a frame
    /// would be lost.
    pub(crate) ready: AtomicBool,
    /// The server asks for a key frame; reset by the reader.
    pub(crate) keyframe: AtomicBool,
    /// Estimated upstream bandwidth, in kbit/s; 0: no estimate.
    pub(crate) estimate_kbps: AtomicU32,
}

/// Received frame, to decode.
#[derive(Debug)]
pub(crate) struct ReceivedVideo {
    pub(crate) data: Arc<[u8]>,
    /// RTP timestamp, converted to a duration.
    pub(crate) timestamp: Duration,
}

/// Where what is received from the watched share goes.
#[derive(Debug)]
pub(crate) struct ViewerRoutes {
    /// Queue of the decoding thread; when full, the frame is lost.
    pub(crate) video: std::sync::mpsc::SyncSender<ReceivedVideo>,
    /// Share sound, towards the audio engine.
    pub(crate) audio: mpsc::Sender<IncomingFrame>,
}

/// Offer to send: its SDP, and the role of each of its active lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScreenOffer {
    pub(crate) sdp: String,
    pub(crate) tracks: Vec<OfferedTrack>,
}

/// Task's response to a command: the offer to send, if there is one.
type Reply = oneshot::Sender<Result<Option<ScreenOffer>, VoiceError>>;

/// Command passed to the task.
enum Command {
    /// Server answer to the current offer; returns the next offer if
    /// tracks remain to add.
    Answer(String, Reply),
    /// Wanted tracks; returns an offer if renegotiation is needed now.
    Want(ScreenTracks, Reply),
    /// The server refused the pending offer; returns the next offer if
    /// tracks were requested since.
    Refused(Reply),
    /// Encoded frame to send.
    Video(EncodedFrame),
    /// Stereo Opus frame of the share sound.
    Audio(OutgoingFrame),
    /// Outgoing share: signals from the encoding thread, or end of the share.
    Sender(Option<Arc<SenderSignals>>),
    /// Viewer routes (decoding thread, audio engine).
    Viewer(Option<ViewerRoutes>),
    /// Watched sharer, or nothing any more.
    Watch(Option<disvoice_protocol::UserId>),
    /// The decoding thread could not decode a frame.
    DecodeFailed,
    /// Closing, with the DTLS end.
    Close,
}

/// Sending media to the session, usable from any thread and
/// without waiting: a command that finds no room is lost,
/// like a late packet.
#[derive(Debug, Clone)]
pub(crate) struct ScreenOutlet {
    commands: mpsc::Sender<Command>,
}

impl ScreenOutlet {
    /// Encoded frame; `false` if it is lost.
    pub(crate) fn video(&self, frame: EncodedFrame) -> bool {
        self.commands.try_send(Command::Video(frame)).is_ok()
    }

    /// Frame of the share sound; `false` if it is lost.
    pub(crate) fn audio(&self, frame: OutgoingFrame) -> bool {
        self.commands.try_send(Command::Audio(frame)).is_ok()
    }

    /// A frame could not be decoded.
    pub(crate) fn decode_failed(&self) {
        let _ = self.commands.try_send(Command::DecodeFailed);
    }

    /// Is the session closed?
    pub(crate) fn is_closed(&self) -> bool {
        self.commands.is_closed()
    }
}

impl Drop for ScreenSession {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Command")
    }
}

/// `screen` session open to the server's screen relay.
pub(crate) struct ScreenSession {
    commands: mpsc::Sender<Command>,
    connected: watch::Receiver<bool>,
    /// Session task; `None` once closed.
    task: Option<JoinHandle<()>>,
}

impl ScreenSession {
    /// Prepares the session on `local_ip` (local address towards the server),
    /// with no track: the first offer comes with the first wanted track
    /// ([`Self::want`]).
    pub(crate) async fn start(local_ip: IpAddr) -> Result<Self, VoiceError> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let (connected_tx, connected) = watch::channel(false);
        let transport = Transport::new(socket, connected_tx)?;
        let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
        let task = tokio::spawn(transport.run(receiver));
        Ok(Self {
            commands,
            connected,
            task: Some(task),
        })
    }

    /// Server answer; returns the next offer if tracks remain to
    /// add.
    pub(crate) async fn accept_answer(
        &self,
        sdp: String,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(|reply| Command::Answer(sdp, reply)).await
    }

    /// Adds these tracks if they are missing; returns the offer to send, or
    /// `None` if nothing is missing or if an offer already awaits its answer.
    pub(crate) async fn want(
        &self,
        tracks: ScreenTracks,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(|reply| Command::Want(tracks, reply)).await
    }

    /// The server refused the pending offer: it is cancelled. Returns
    /// the next offer if tracks were requested since.
    pub(crate) async fn refused(&self) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(Command::Refused).await
    }

    /// Plugs (or unplugs) the encoding thread.
    pub(crate) async fn set_sender(
        &self,
        signals: Option<Arc<SenderSignals>>,
    ) -> Result<(), VoiceError> {
        self.command(Command::Sender(signals)).await
    }

    /// Plugs (or unplugs) the decoding thread and the audio engine.
    pub(crate) async fn set_viewer(&self, routes: Option<ViewerRoutes>) -> Result<(), VoiceError> {
        self.command(Command::Viewer(routes)).await
    }

    /// Watched share: nothing is decoded before its next key frame.
    pub(crate) async fn watch(
        &self,
        sharer: Option<disvoice_protocol::UserId>,
    ) -> Result<(), VoiceError> {
        self.command(Command::Watch(sharer)).await
    }

    /// Sending media without waiting.
    pub(crate) fn outlet(&self) -> ScreenOutlet {
        ScreenOutlet {
            commands: self.commands.clone(),
        }
    }

    /// Follows the session state: `true` once established.
    pub(crate) fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Stops the session task without dropping it: the following
    /// commands fail (tests of a lost session).
    #[cfg(test)]
    pub(crate) async fn shut_down(&self) {
        let _ = self.commands.send(Command::Close).await;
        self.commands.closed().await;
    }

    /// Closes the session (DTLS end sent to the server).
    pub(crate) async fn close(mut self) {
        let _ = self.commands.send(Command::Close).await;
        if let Some(task) = self.task.take()
            && let Err(error) = task.await
        {
            tracing::warn!("\"screen\" session stopped: {error}");
        }
    }

    /// Command that waits for an offer in return.
    async fn ask(
        &self,
        command: impl FnOnce(Reply) -> Command,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        let (reply, done) = oneshot::channel();
        self.command(command(reply)).await?;
        done.await.map_err(|_| VoiceError::Closed)?
    }

    async fn command(&self, command: Command) -> Result<(), VoiceError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| VoiceError::Closed)
    }
}
