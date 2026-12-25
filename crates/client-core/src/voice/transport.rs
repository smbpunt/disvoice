//! Voice transport task: owns the WebRTC session (str0m) and its
//! UDP port. Sends the client's Opus frames on its track, and returns those
//! of the other participants, identified by the track that carries them.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::UserId;
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};

use super::speakers::Speakers;
use super::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError};

/// UDP receive buffer size.
const DATAGRAM_BUFFER: usize = 2048;

/// Maximum wait with no deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Command sent to the task.
pub(super) enum Command {
    /// Server answer to the initial offer.
    Answer(String, oneshot::Sender<Result<(), VoiceError>>),
    /// Server offer; the SDP answer is returned.
    Offer(String, oneshot::Sender<Result<String, VoiceError>>),
    /// Association of a track with a speaker.
    Track(UserId, Mid),
    /// ICE candidate from the server.
    Candidate(String),
    /// Opus frame to send.
    Frame(OutgoingFrame),
}

/// Client WebRTC session and the speaker of each track.
pub(super) struct Transport {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    own_mid: Mid,
    pending: Option<SdpPendingOffer>,
    speakers: Speakers,
    frames: mpsc::Sender<IncomingFrame>,
    connected: watch::Sender<bool>,
}

impl Transport {
    /// Prepares the session and its initial offer (one outgoing audio track).
    pub(super) fn new(
        crypto: Arc<CryptoProvider>,
        socket: UdpSocket,
        frames: mpsc::Sender<IncomingFrame>,
        connected: watch::Sender<bool>,
    ) -> Result<(Self, String), VoiceError> {
        let local = socket.local_addr()?;
        let mut rtc = Rtc::builder()
            .set_crypto_provider(crypto)
            .clear_codecs()
            .enable_opus(true, false)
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
            speakers: Speakers::default(),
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
                    Ok((length, source)) => {
                        // A `voice_track` already received comes before the
                        // voice it announces.
                        while let Ok(command) = commands.try_recv() {
                            self.execute(command);
                        }
                        self.receive(source, &buffer[..length]);
                    }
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
            Command::Track(user, mid) => {
                self.speakers.assign(mid, user, Instant::now());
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

    fn accept_answer(&mut self, sdp: &str) -> Result<(), VoiceError> {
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

    fn accept_offer(&mut self, sdp: &str) -> Result<String, VoiceError> {
        let offer = str0m::change::SdpOffer::from_sdp_string(sdp).map_err(VoiceError::sdp)?;
        let answer = self
            .rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(VoiceError::sdp)?;
        Ok(answer.to_sdp_string())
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
                let speaker = self.speakers.speaker_of(data.mid, data.network_time);
                let Some(user_id) = speaker else {
                    return;
                };
                let frame = IncomingFrame {
                    user_id,
                    rtp_time: data.time.numer(),
                    payload: data.data,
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
