//! Client voice transport: WebRTC session (str0m) to the server's relay,
//! independent of the sound card. It is given already-encoded Opus frames
//! (48 kHz, 20 ms); it returns those of the other participants,
//! identified by their speaker. The audio chain (capture, Opus, playback)
//! plugs in above it.
//!
//! Signalling goes through the [`Connection`]: the application reads the
//! server messages and gives each one to [`VoiceSession::handle_server_message`],
//! which may return a response to send back.

#[cfg(feature = "share")]
pub(crate) mod screen_transport;
mod signal;
mod speakers;
mod transport;

use std::net::IpAddr;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, OfferSession, SelfVoice, ServerMessage,
    SessionDescription, UserId,
};
use str0m::media::Mid;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::connection::{Connection, ConnectionError};
use signal::VoiceSignal;
use transport::{Command, Transport};

/// Samples per frame: 20 ms at 48 kHz.
pub const SAMPLES_PER_FRAME: u64 = 960;

/// Received frames waiting to be played, per session (one second of five
/// speakers).
const INCOMING_CAPACITY: usize = 256;

/// Frames waiting to be sent.
const OUTGOING_CAPACITY: usize = 64;

/// Encoded Opus frame to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingFrame {
    /// Number of the 20 ms frame since the start of transmission; a jump
    /// in the number corresponds to a silence (voice activation).
    pub sequence: u64,
    /// Paquet Opus.
    pub payload: Vec<u8>,
}

/// Opus frame received from another participant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingFrame {
    /// Locuteur.
    pub user_id: UserId,
    /// RTP timestamp, in samples at 48 kHz.
    pub rtp_time: u64,
    /// Opus packet, as sent by the speaker.
    pub payload: Arc<[u8]>,
}

/// Voice transport error.
#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    /// UDP port.
    #[error("réseau : {0}")]
    Io(#[from] std::io::Error),
    /// SDP description refused or unreadable.
    #[error("SDP : {0}")]
    Sdp(String),
    /// Erreur WebRTC.
    #[error("WebRTC : {0}")]
    Rtc(String),
    /// The voice session is closed.
    #[error("session vocale fermée")]
    Closed,
    /// The send queue is full: the frame is lost.
    #[error("file d'envoi pleine")]
    Busy,
    /// Signalling on the WebSocket.
    #[error(transparent)]
    Connection(#[from] ConnectionError),
}

impl VoiceError {
    /// SDP description refused or unreadable.
    pub(crate) fn sdp(error: impl std::fmt::Display) -> Self {
        Self::Sdp(error.to_string())
    }
}

/// Voice session open to a server's relay.
pub struct VoiceSession {
    commands: mpsc::Sender<Command>,
    frames: mpsc::Receiver<IncomingFrame>,
    connected: watch::Receiver<bool>,
    /// Frames handed to the transport since the opening.
    sent: watch::Sender<u64>,
    task: JoinHandle<()>,
}

impl VoiceSession {
    /// Joins the voice channel `channel` and opens the WebRTC session: sends
    /// `join_voice` then the SDP offer. The rest of the signalling arrives
    /// through [`Connection::next_message`] and goes through
    /// [`Self::handle_server_message`].
    ///
    /// The server closes the WebRTC session on each `join_voice` (even to
    /// the same channel): changing channel means closing this session and
    /// reopening one with `join`.
    pub async fn join(connection: &mut Connection, channel: ChannelId) -> Result<Self, VoiceError> {
        let local_ip = connection.local_addr()?.ip();
        connection
            .send(ClientMessage::JoinVoice {
                channel_id: channel,
                // Without microphone or headset buttons (command-line tool,
                // load test, server tests): always open. The
                // graphical client goes through the server manager,
                // which sends the chosen state (F140).
                self_voice: SelfVoice::Open,
            })
            .await?;
        let (session, offer) = Self::start(local_ip).await?;
        connection.send(offer).await?;
        Ok(session)
    }

    /// Opens a WebRTC session on `local_ip` (local address towards the
    /// server); returns the offer `sdp_offer` to send.
    pub async fn start(local_ip: IpAddr) -> Result<(Self, ClientMessage), VoiceError> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let crypto = Arc::new(str0m::crypto::from_feature_flags());
        let (frames_tx, frames) = mpsc::channel(INCOMING_CAPACITY);
        let (connected_tx, connected) = watch::channel(false);
        let (transport, offer) = Transport::new(crypto, socket, frames_tx, connected_tx)?;
        let sdp = SessionDescription::new(offer).map_err(VoiceError::sdp)?;
        let (commands, receiver) = mpsc::channel(OUTGOING_CAPACITY);
        let task = tokio::spawn(transport.run(receiver));
        let session = Self {
            commands,
            frames,
            connected,
            sent: watch::Sender::new(0),
            task,
        };
        let offer = ClientMessage::SdpOffer {
            session: OfferSession::Voice,
            sdp,
        };
        Ok((session, offer))
    }

    /// Handles a server message if it concerns voice transport;
    /// returns the response to send to the server, if any.
    ///
    /// Give the messages in the order of [`Connection::next_message`], each
    /// one before reading the next: the server takes the pong of the
    /// connection for proof that a `voice_track` was applied. The requests of
    /// [`Connection`] that wait for their answer set aside what arrives
    /// meanwhile: not to be used while in voice.
    pub async fn handle_server_message(
        &self,
        message: &ServerMessage,
    ) -> Result<Option<ClientMessage>, VoiceError> {
        let Some(signal) = VoiceSignal::from_message(message) else {
            return Ok(None);
        };
        match signal {
            VoiceSignal::Answer(sdp) => {
                let (reply, done) = oneshot::channel();
                self.command(Command::Answer(sdp.into_inner(), reply))
                    .await?;
                done.await.map_err(|_| VoiceError::Closed)??;
                Ok(None)
            }
            VoiceSignal::Offer(sdp) => {
                let (reply, done) = oneshot::channel();
                self.command(Command::Offer(sdp.into_inner(), reply))
                    .await?;
                let answer = done.await.map_err(|_| VoiceError::Closed)??;
                let sdp = SessionDescription::new(answer).map_err(VoiceError::sdp)?;
                Ok(Some(ClientMessage::SdpAnswer {
                    session: MediaSession::Voice,
                    sdp,
                }))
            }
            VoiceSignal::Track(user, mid) => {
                self.command(Command::Track(user, Mid::from(mid.as_str())))
                    .await?;
                Ok(None)
            }
            VoiceSignal::Candidate(line) => {
                self.command(Command::Candidate(line.into_inner())).await?;
                Ok(None)
            }
        }
    }

    /// Waits for the session to be established (ICE and DTLS); frames
    /// sent before are lost.
    pub async fn connected(&mut self) -> Result<(), VoiceError> {
        self.connected
            .wait_for(|connected| *connected)
            .await
            .map(|_| ())
            .map_err(|_| VoiceError::Closed)
    }

    /// Follows the session state: `true` once established, `false`
    /// before and after it closes.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Sends an Opus frame without waiting; if the queue is full, the
    /// frame is lost (`Busy`), as a late audio packet would be.
    pub fn send_frame(&self, frame: OutgoingFrame) -> Result<(), VoiceError> {
        self.commands
            .try_send(Command::Frame(frame))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => VoiceError::Busy,
                mpsc::error::TrySendError::Closed(_) => VoiceError::Closed,
            })?;
        self.sent.send_modify(|sent| *sent += 1);
        Ok(())
    }

    /// Follows the number of frames sent since the session opened: it does
    /// not move while the microphone is closed (F447).
    pub fn frames_sent(&self) -> watch::Receiver<u64> {
        self.sent.subscribe()
    }

    /// Next frame received from another participant; `None` when the
    /// session is closed.
    pub async fn next_frame(&mut self) -> Option<IncomingFrame> {
        self.frames.recv().await
    }

    /// Closes the WebRTC session (without leaving the channel: send
    /// `leave_voice` for that).
    pub async fn close(self) {
        drop(self.commands);
        if let Err(error) = self.task.await {
            tracing::warn!("voice transport stopped: {error}");
        }
    }

    async fn command(&self, command: Command) -> Result<(), VoiceError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| VoiceError::Closed)
    }
}
