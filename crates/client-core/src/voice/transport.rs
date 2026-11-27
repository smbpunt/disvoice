//! Tâche du transport vocal : possède la session WebRTC (str0m) et son
//! port UDP. Envoie les trames Opus du client sur sa piste, et rend celles
//! des autres participants, identifiées par la piste qui les porte.

use std::collections::HashMap;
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

use super::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError};

/// Taille du tampon de réception UDP.
const DATAGRAM_BUFFER: usize = 2048;

/// Attente maximale sans échéance.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Commande envoyée à la tâche.
pub(super) enum Command {
    /// Réponse du serveur à l'offre initiale.
    Answer(String, oneshot::Sender<Result<(), VoiceError>>),
    /// Offre du serveur ; la réponse SDP est rendue.
    Offer(String, oneshot::Sender<Result<String, VoiceError>>),
    /// Association d'une piste à un locuteur.
    Track(UserId, Mid),
    /// Candidat ICE du serveur.
    Candidate(String),
    /// Trame Opus à envoyer.
    Frame(OutgoingFrame),
}

/// Session WebRTC du client et sa table piste → locuteur.
pub(super) struct Transport {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    own_mid: Mid,
    pending: Option<SdpPendingOffer>,
    speakers: HashMap<Mid, UserId>,
    frames: mpsc::Sender<IncomingFrame>,
    connected: watch::Sender<bool>,
}

impl Transport {
    /// Prépare la session et son offre initiale (une piste audio en envoi).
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
            speakers: HashMap::new(),
            frames,
            connected,
        };
        Ok((transport, offer.to_sdp_string()))
    }

    /// Boucle de la tâche, jusqu'à la fermeture de la session.
    pub(super) async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.rtc.is_alive() {
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => match received {
                    Ok((length, source)) => self.receive(source, &buffer[..length]),
                    Err(error) => tracing::debug!("réception UDP : {error}"),
                },
                command = commands.recv() => match command {
                    Some(command) => self.execute(command),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        // Laisse partir la fin de session (RTCP BYE, DTLS).
                        self.poll();
                        break;
                    }
                },
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        // Indique la fin de session à ceux qui attendaient la connexion.
        let _ = self.connected.send(false);
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::warn!("session vocale fermée : {error}");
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
                self.speakers.insert(mid, user);
            }
            Command::Candidate(line) => {
                let text = line.strip_prefix("a=").unwrap_or(&line);
                match Candidate::from_sdp_string(text) {
                    Ok(candidate) => self.rtc.add_remote_candidate(candidate),
                    Err(error) => tracing::debug!("candidat ICE ignoré : {error}"),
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

    /// Envoie une trame sur la piste du client. Avant la connexion, la
    /// trame est perdue, comme le serait de l'audio en direct.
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
            tracing::debug!("trame non envoyée : {error}");
        }
    }

    /// Vide les sorties de la session ; rend la prochaine échéance.
    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    // UDP : un datagramme perdu faute de place est acceptable.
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
                let Some(user_id) = self.speakers.get(&data.mid).copied() else {
                    return;
                };
                let frame = IncomingFrame {
                    user_id,
                    rtp_time: data.time.numer(),
                    payload: data.data,
                };
                // Consommateur en retard : la trame est perdue plutôt que
                // de bloquer le transport.
                let _ = self.frames.try_send(frame);
            }
            // Statistiques, pistes ajoutées… : rien à faire ici.
            _ => {}
        }
    }
}
