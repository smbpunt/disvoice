//! Voice transport task: owns the WebRTC session (str0m) and its
//! UDP port. Sends the client's Opus frames on its track, and returns those
//! of the other participants and of the music, told apart by the track that
//! carries them.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::TrackSource;
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};

use super::{IncomingFrame, MusicFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError, VoiceFrame};
use crate::inbox::let_go;

/// UDP receive buffer size.
const DATAGRAM_BUFFER: usize = 2048;

/// Maximum wait with no deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Command sent to the task.
pub(super) enum Command {
    /// Server answer to the initial offer.
    Answer(String, oneshot::Sender<Result<(), VoiceError>>),
    /// Server offer; the SDP answer is returned, `None` if the offer is not
    /// for this session.
    Offer(String, oneshot::Sender<Result<Option<String>, VoiceError>>),
    /// Association of a track with what it carries.
    Track(TrackSource, Mid),
    /// ICE candidate from the server.
    Candidate(String),
    /// Opus frame to send.
    Frame(OutgoingFrame),
}

/// Client WebRTC session and what each of its tracks carries.
pub(super) struct Transport {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    own_mid: Mid,
    /// The offer of this session, until the server answers it.
    pending: Option<SdpPendingOffer>,
    sources: HashMap<Mid, TrackSource>,
    frames: mpsc::Sender<VoiceFrame>,
    connected: watch::Sender<bool>,
}

impl Transport {
    /// Prepares the session and its initial offer (one outgoing audio track).
    pub(super) fn new(
        crypto: Arc<CryptoProvider>,
        socket: UdpSocket,
        frames: mpsc::Sender<VoiceFrame>,
        connected: watch::Sender<bool>,
    ) -> Result<(Self, String), VoiceError> {
        let local = socket.local_addr()?;
        let mut rtc = Rtc::builder()
            .set_crypto_provider(crypto)
            .clear_codecs()
            .enable_opus(true, false)
            // The jitter buffers put the frames back in order themselves: held
            // here, those that follow a lost one would come 300 ms late.
            .set_reordering_size_audio(0)
            .build(Instant::now());
        let candidate =
            Candidate::host(local, "udp").map_err(|error| VoiceError::Rtc(error.to_string()))?;
        rtc.add_local_candidate(candidate);
        let mut changes = rtc.sdp_api();
        let own_mid = changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (offer, pending) = changes
            .apply()
            .ok_or_else(|| VoiceError::Rtc("offre initiale vide".into()))?;
        let transport = Self {
            rtc,
            socket,
            local,
            own_mid,
            pending: Some(pending),
            sources: HashMap::new(),
            frames,
            connected,
        };
        Ok((transport, offer.to_sdp_string()))
    }

    /// Task loop, until the session closes.
    pub(super) async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.rtc.is_alive() {
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => match received {
                    Ok((length, source)) => self.receive(source, &buffer[..length]),
                    Err(error) => tracing::debug!("UDP receive: {error}"),
                },
                command = commands.recv() => match command {
                    Some(command) => self.execute(command),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        // Lets the end of the session go out (RTCP BYE, DTLS).
                        self.poll();
                        break;
                    }
                },
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        // Signals the end of the session to those waiting for the connection.
        let _ = self.connected.send(false);
        let_go(commands).await;
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::warn!("voice session closed: {error}");
            self.rtc.disconnect();
        }
    }

    fn execute(&mut self, command: Command) {
        match command {
            Command::Answer(sdp, reply) => {
                let _ = reply.send(self.accept_answer(&sdp));
            }
            Command::Offer(sdp, reply) => {
                let _ = reply.send(self.accept_offer(&sdp));
            }
            Command::Track(source, mid) => {
                self.sources.insert(mid, source);
            }
            Command::Candidate(line) => {
                let text = line.strip_prefix("a=").unwrap_or(&line);
                match Candidate::from_sdp_string(text) {
                    Ok(candidate) => self.rtc.add_remote_candidate(candidate),
                    Err(error) => tracing::debug!("ICE candidate ignored: {error}"),
                }
            }
            Command::Frame(frame) => self.write(frame),
        }
    }

    /// Answer to the offer of this session. One to the offer of the session
    /// just left is ignored: it does not name our track, whose identifier is
    /// drawn at random.
    fn accept_answer(&mut self, sdp: &str) -> Result<(), VoiceError> {
        let ours = format!("a=mid:{}", self.own_mid);
        if self.pending.is_some() && !sdp.lines().any(|line| line == ours) {
            tracing::debug!("answer to another voice session ignored");
            return Ok(());
        }
        let answer = str0m::change::SdpAnswer::from_sdp_string(sdp).map_err(VoiceError::sdp)?;
        let pending = self
            .pending
            .take()
            .ok_or_else(|| VoiceError::Sdp("réponse sans offre en attente".into()))?;
        self.rtc
            .sdp_api()
            .accept_answer(pending, answer)
            .map_err(VoiceError::sdp)
    }

    /// Offer of the server; the answer to send. The server answers ours before
    /// it makes any: one that comes sooner is for the session just left, and
    /// taking it would lose our own.
    fn accept_offer(&mut self, sdp: &str) -> Result<Option<String>, VoiceError> {
        if self.pending.is_some() {
            tracing::debug!("offer to another voice session ignored");
            return Ok(None);
        }
        let offer = str0m::change::SdpOffer::from_sdp_string(sdp).map_err(VoiceError::sdp)?;
        let answer = self
            .rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(VoiceError::sdp)?;
        Ok(Some(answer.to_sdp_string()))
    }

    /// Sends a frame on the client's track. Before the connection, the
    /// frame is lost, as live audio would be.
    fn write(&mut self, frame: OutgoingFrame) {
        let Some(writer) = self.rtc.writer(self.own_mid) else {
            return;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return;
        };
        let rtp_time = MediaTime::new(
            frame.sequence.wrapping_mul(SAMPLES_PER_FRAME),
            Frequency::FORTY_EIGHT_KHZ,
        );
        if let Err(error) = writer.write(pt, Instant::now(), rtp_time, frame.payload) {
            tracing::debug!("frame not sent: {error}");
        }
    }

    /// Drains the session outputs; returns the next deadline.
    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    // UDP: a datagram lost for lack of room is acceptable.
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(error) => {
                    tracing::warn!("session vocale en erreur : {error}");
                    self.rtc.disconnect();
                }
            }
        }
        Instant::now() + IDLE_WAKEUP
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => {
                let _ = self.connected.send(true);
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::MediaData(data) => {
                let Some(source) = self.sources.get(&data.mid).copied() else {
                    return;
                };
                let (rtp_time, payload) = (data.time.numer(), data.data);
                let frame = match source {
                    TrackSource::Member { user_id } => VoiceFrame::Member(IncomingFrame {
                        user_id,
                        rtp_time,
                        payload,
                    }),
                    TrackSource::Music => VoiceFrame::Music(MusicFrame { rtp_time, payload }),
                    TrackSource::Unknown => return,
                };
                // Late consumer: the frame is lost rather than
                // blocking the transport.
                let _ = self.frames.try_send(frame);
            }
            // Statistics, added tracks...: nothing to do here.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
