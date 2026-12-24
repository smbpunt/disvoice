//! Screen share relay (F117, F120, F124, F125), in its own
//! Tokio task: video never goes through the voice task and thus does not
//! delay voice.
//!
//! The task owns the `screen` sessions and receives their datagrams from
//! the receive loop. The voice task, which holds the seats and the
//! announced shares, signals each change to it (`VoiceEvent`);
//! the WebSocket sessions pass it the SDP offer and the candidates of their
//! `screen` session. Both arrive in the same queue, in order:
//! an accepted `set_video_views` always precedes the offer that follows it.

mod budget;
mod keyframe;
mod peer;
mod relay;
mod sessions;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, OfferedTracks, SessionDescription, ShareAudio, UserId,
    VideoBitrate,
};
use str0m::config::CryptoProvider;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use super::demux::{Datagram, RouteChange};
use super::link::Endpoint;
use super::presence::Participant;
use sessions::Sessions;

/// Maximum wait without a deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Already arrived datagrams handled in a row before yielding to the
/// commands and deadlines.
const DATAGRAM_BATCH: usize = 64;

/// Change signaled by the voice task, which decides it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VoiceEvent {
    /// This WebSocket session occupies a seat in voice.
    Seated(Participant),
    /// This user left voice (departure, move, removal,
    /// disconnection): their `screen` session closes.
    Left(UserId),
    /// This user shares, with or without sound.
    ShareStarted(UserId, ShareAudio),
    /// Their share stopped.
    ShareStopped(UserId),
    /// This viewer watches this share, in place of the previous one.
    Watch {
        /// Viewer.
        viewer: UserId,
        /// Sharer watched.
        sharer: UserId,
    },
    /// This viewer watches nothing anymore.
    Unwatch(UserId),
}

/// Response to an offer: the SDP answer.
type AnswerReply = oneshot::Sender<Result<SessionDescription, ErrorCode>>;

enum Command {
    Voice(VoiceEvent),
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
        reply: AnswerReply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: oneshot::Sender<Result<(), ErrorCode>>,
    },
    Bitrate(VideoBitrate),
}

/// Access to the screen task.
///
/// Unbounded queue: the voice task must never wait for the screen, and
/// each WebSocket session has only one request in progress at a time (bounded
/// by its pace): the queue grows only with the number of sessions.
#[derive(Clone)]
pub(crate) struct ScreenHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl ScreenHandle {
    /// Signals a change of seats or shares, without waiting.
    pub(crate) fn notify(&self, event: VoiceEvent) {
        // Task stopped: the server is stopping.
        let _ = self.commands.send(Command::Voice(event));
    }

    /// SDP offer of the `screen` session of `who`; returns the answer.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
    ) -> Result<SessionDescription, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Offer {
            who,
            local_ip,
            sdp,
            tracks,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// ICE candidate of the `screen` session of `who`.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Candidate {
            who,
            candidate,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// New bitrate ceiling of a share (F125).
    pub(crate) fn set_bitrate(&self, cap: VideoBitrate) {
        let _ = self.commands.send(Command::Bitrate(cap));
    }
}

/// The screen task stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("screen task stopped")]
struct ScreenClosed;

fn closed<E>(_: E) -> ErrorCode {
    crate::net::internal(ScreenClosed)
}

/// What the task shares with the rest of voice.
pub(crate) struct Setup {
    /// UDP port, for sending.
    pub(crate) socket: Arc<UdpSocket>,
    /// Cryptographic provider of DTLS-SRTP.
    pub(crate) crypto: Arc<CryptoProvider>,
    /// Address of the UDP port announced to clients.
    pub(crate) endpoint: Endpoint,
    /// Bitrate ceiling of a share at startup.
    pub(crate) cap: VideoBitrate,
    /// Routing table of the receive loop.
    pub(crate) routes: mpsc::UnboundedSender<RouteChange>,
}

/// Starts the task; it stops with the receive loop (end of
/// `datagrams`).
pub(crate) fn spawn(
    setup: Setup,
    datagrams: mpsc::Receiver<Datagram>,
) -> (ScreenHandle, JoinHandle<()>) {
    let (commands, receiver) = mpsc::unbounded_channel();
    let socket = Arc::clone(&setup.socket);
    let sessions = Sessions::new(setup);
    let task = tokio::spawn(run(socket, datagrams, receiver, sessions));
    (ScreenHandle { commands }, task)
}

async fn run(
    socket: Arc<UdpSocket>,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    mut sessions: Sessions,
) {
    loop {
        let now = Instant::now();
        let deadline = sessions.next_deadline(now).unwrap_or(now + IDLE_WAKEUP);
        tokio::select! {
            datagram = datagrams.recv() => {
                let Some(datagram) = datagram else { break };
                sessions.receive(&socket, &datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = datagrams.try_recv() else { break };
                    sessions.receive(&socket, &datagram);
                }
            }
            command = commands.recv() => {
                let Some(command) = command else { break };
                execute(&mut sessions, &socket, command);
                sessions.flush(&socket);
            }
            () = tokio::time::sleep_until(deadline.into()) => {
                sessions.tick(&socket, Instant::now());
            }
        }
        sessions.request_keyframes(&socket, Instant::now());
    }
}

fn execute(sessions: &mut Sessions, socket: &UdpSocket, command: Command) {
    let now = Instant::now();
    match command {
        Command::Voice(event) => sessions.on_voice(socket, event, now),
        Command::Offer {
            who,
            local_ip,
            sdp,
            tracks,
            reply,
        } => {
            let _ = reply.send(sessions.offer(who, local_ip, (&sdp, &tracks), now));
        }
        Command::Candidate {
            who,
            candidate,
            reply,
        } => {
            let _ = reply.send(sessions.candidate(who, &candidate));
        }
        Command::Bitrate(cap) => sessions.set_cap(cap, now),
    }
}
