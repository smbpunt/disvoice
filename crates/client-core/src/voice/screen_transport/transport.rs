//! Tâche de la session `screen` : `Rtc` str0m, socket UDP, pistes et routes
//! des partages émis et regardé.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use disvoice_protocol::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Frequency, KeyframeRequestKind, MediaData, MediaTime};
use str0m::media::{Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};

use super::tracks::Negotiation;
use super::{Command, ReceivedVideo, ScreenTracks, SenderSignals, ViewerRoutes};
use crate::media::EncodedFrame;
use crate::media::share::{FrameVerdict, WatchGate};
use crate::voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError};

/// Taille du tampon de réception UDP.
const DATAGRAM_BUFFER: usize = 2048;

/// Attente maximale sans échéance.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Estimation de départ de la bande passante montante : celle du débit de
/// pointe à 30 images par seconde ; l'estimation la corrige ensuite.
const INITIAL_ESTIMATE_KBPS: u64 = 6_000;

/// Horloge RTP de la vidéo, en tics par seconde.
const VIDEO_CLOCK: u64 = 90_000;

/// Tâche de la session : `Rtc`, socket, pistes et routes.
pub(super) struct Transport {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    /// Offre en attente de réponse ; la lâcher l'annule (str0m ne change
    /// rien à la session avant la réponse).
    pending: Option<SdpPendingOffer>,
    negotiation: Negotiation,
    sender: Option<Arc<SenderSignals>>,
    viewer: Option<ViewerRoutes>,
    gate: Option<WatchGate>,
    connected: watch::Sender<bool>,
}

impl Transport {
    pub(super) fn new(
        socket: UdpSocket,
        connected: watch::Sender<bool>,
    ) -> Result<Self, VoiceError> {
        let local = socket.local_addr()?;
        let mut config = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_bwe(Some(Bitrate::kbps(INITIAL_ESTIMATE_KBPS)));
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        let candidate =
            Candidate::host(local, "udp").map_err(|error| VoiceError::Rtc(error.to_string()))?;
        rtc.add_local_candidate(candidate);
        Ok(Self {
            rtc,
            socket,
            local,
            pending: None,
            negotiation: Negotiation::default(),
            sender: None,
            viewer: None,
            gate: None,
            connected,
        })
    }

    /// Ajoute aux pistes voulues ; rend une offre s'il en manque et
    /// qu'aucune offre n'attend.
    pub(super) fn want(&mut self, tracks: ScreenTracks) -> Result<Option<String>, VoiceError> {
        let missing = self.negotiation.want(tracks);
        if missing.is_empty() {
            return Ok(None);
        }
        let mut changes = self.rtc.sdp_api();
        let added: Vec<_> = missing
            .into_iter()
            .map(|(kind, direction)| {
                let mid = changes.add_media(kind, direction, None, None, None);
                (kind, direction, mid)
            })
            .collect();
        let (offer, pending) = changes
            .apply()
            .ok_or_else(|| VoiceError::Rtc("offre « écran » vide".into()))?;
        self.negotiation.offered(&added);
        self.pending = Some(pending);
        Ok(Some(offer.to_sdp_string()))
    }

    /// Réponse du serveur ; rend l'offre suivante s'il reste des pistes à
    /// ajouter. Une réponse inacceptable annule l'offre comme un refus :
    /// l'erreur n'est rendue que s'il n'y a pas d'offre suivante à envoyer.
    pub(super) fn accept_answer(&mut self, sdp: &str) -> Result<Option<String>, VoiceError> {
        let Some(pending) = self.pending.take() else {
            return Err(VoiceError::Sdp("réponse sans offre en attente".into()));
        };
        let accepted = SdpAnswer::from_sdp_string(sdp)
            .map_err(VoiceError::sdp)
            .and_then(|answer| {
                let api = self.rtc.sdp_api();
                api.accept_answer(pending, answer).map_err(VoiceError::sdp)
            });
        match accepted {
            Ok(()) => {
                let queued = self.negotiation.answered();
                self.publish_sender_state();
                if self
                    .gate
                    .as_mut()
                    .is_some_and(|gate| gate.answered(Instant::now()))
                {
                    self.request_keyframe();
                }
                self.want(queued)
            }
            Err(error) => {
                tracing::warn!("réponse « écran » inacceptable : {error}");
                match self.forget_offer()? {
                    Some(next) => Ok(Some(next)),
                    None => Err(error),
                }
            }
        }
    }

    /// Le serveur a refusé l'offre en attente ; rend l'offre suivante s'il
    /// reste des pistes demandées depuis.
    pub(super) fn refuse(&mut self) -> Result<Option<String>, VoiceError> {
        if self.pending.is_none() {
            return Ok(None);
        }
        self.forget_offer()
    }

    /// Annule l'offre en attente : la lâcher suffit à str0m.
    fn forget_offer(&mut self) -> Result<Option<String>, VoiceError> {
        self.pending = None;
        let queued = self.negotiation.refused();
        self.want(queued)
    }

    pub(super) async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.rtc.is_alive() {
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => match received {
                    Ok((length, source)) => self.receive(source, &buffer[..length]),
                    Err(error) => tracing::debug!("réception UDP (écran) : {error}"),
                },
                command = commands.recv() => match command {
                    Some(Command::Close) | None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        // Laisse partir la fin de session (DTLS).
                        self.poll();
                        break;
                    }
                    Some(command) => self.execute(command),
                },
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        self.set_connected(false);
    }

    fn execute(&mut self, command: Command) {
        match command {
            Command::Answer(sdp, reply) => {
                let _ = reply.send(self.accept_answer(&sdp));
            }
            Command::Want(tracks, reply) => {
                let _ = reply.send(self.want(tracks));
            }
            Command::Refused(reply) => {
                let _ = reply.send(self.refuse());
            }
            Command::Video(frame) => self.write_video(frame),
            Command::Audio(frame) => self.write_audio(frame),
            Command::Sender(signals) => {
                self.sender = signals;
                self.publish_sender_state();
            }
            Command::Viewer(routes) => self.viewer = routes,
            Command::Watch(sharer) => {
                // Ce qui attend déjà dans la socket vient du partage d'avant :
                // lu maintenant, avant de changer de porte, pour ne pas être
                // pris pour le nouveau (la tâche a pu prendre du retard).
                self.drain();
                self.gate = sharer.map(WatchGate::new);
            }
            Command::DecodeFailed => {
                if let Some(gate) = &mut self.gate
                    && gate.lost(Instant::now())
                {
                    self.request_keyframe();
                }
            }
            // Traitée par la boucle.
            Command::Close => {}
        }
    }

    /// Traite tous les datagrammes déjà reçus, sans attendre.
    fn drain(&mut self) {
        let mut buffer = [0u8; DATAGRAM_BUFFER];
        while let Ok((length, source)) = self.socket.try_recv_from(&mut buffer) {
            self.receive(source, &buffer[..length]);
        }
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::warn!("session « écran » fermée : {error}");
            self.rtc.disconnect();
        }
    }

    /// Envoie une image sur la piste vidéo émise, horodatée à 90 kHz. Une
    /// image perdue ici rend une image clé due : la suite ne se décoderait
    /// pas sans elle.
    fn write_video(&mut self, frame: EncodedFrame) {
        let ticks = frame.timestamp().as_micros() as u64 * VIDEO_CLOCK / 1_000_000;
        let time = MediaTime::new(ticks, Frequency::NINETY_KHZ);
        let mid = self.negotiation.mids().video_out;
        if !self.write(mid, time, frame.into_data())
            && let Some(signals) = &self.sender
        {
            signals.keyframe.store(true, Ordering::Relaxed);
        }
    }

    /// Envoie une trame du son du partage.
    fn write_audio(&mut self, frame: OutgoingFrame) {
        let time = MediaTime::new(
            frame.sequence.wrapping_mul(SAMPLES_PER_FRAME),
            Frequency::FORTY_EIGHT_KHZ,
        );
        let mid = self.negotiation.mids().audio_out;
        self.write(mid, time, frame.payload);
    }

    /// Écrit sur une piste émise négociée ; `false` si le média est perdu
    /// (piste pas encore négociée, session pas établie), comme le serait
    /// du média en direct.
    fn write(&mut self, mid: Option<Mid>, time: MediaTime, payload: Vec<u8>) -> bool {
        let Some(writer) = mid.and_then(|mid| self.rtc.writer(mid)) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        match writer.write(pt, Instant::now(), time, payload) {
            Ok(()) => true,
            Err(error) => {
                tracing::debug!("média non envoyé (écran) : {error}");
                false
            }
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
                    tracing::warn!("session « écran » en erreur : {error}");
                    self.rtc.disconnect();
                }
            }
        }
        Instant::now() + IDLE_WAKEUP
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => self.set_connected(true),
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::KeyframeRequest(request)
                if Some(request.mid) == self.negotiation.mids().video_out =>
            {
                if let Some(signals) = &self.sender {
                    signals.keyframe.store(true, Ordering::Relaxed);
                }
            }
            Event::EgressBitrateEstimate(
                BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
            ) => {
                if let Some(signals) = &self.sender {
                    let kbps = (estimate.as_u64() / 1000).clamp(1, u64::from(u32::MAX)) as u32;
                    signals.estimate_kbps.store(kbps, Ordering::Relaxed);
                }
            }
            Event::MediaData(data) => self.on_media(data),
            // Statistiques, pistes annoncées… : rien à faire ici.
            _ => {}
        }
    }

    fn on_media(&mut self, data: MediaData) {
        let (Some(gate), Some(routes)) = (&mut self.gate, &self.viewer) else {
            return;
        };
        let mids = self.negotiation.mids();
        if Some(data.mid) == mids.audio_in {
            // Rien avant la première image clé du partageur : une trame
            // encore en route du partage précédent prendrait son nom.
            if !gate.audio_allowed() {
                return;
            }
            let frame = IncomingFrame {
                user_id: gate.sharer(),
                rtp_time: data.time.numer(),
                payload: data.data,
            };
            // Moteur audio en retard : la trame est perdue.
            let _ = routes.audio.try_send(frame);
            return;
        }
        if Some(data.mid) != mids.video_in {
            return;
        }
        let now = Instant::now();
        let request = match gate.on_frame(data.contiguous, data.is_keyframe(), now) {
            FrameVerdict::Decode => {
                let video = ReceivedVideo {
                    timestamp: Duration::from_micros(data.time.numer() * 1_000_000 / VIDEO_CLOCK),
                    data: data.data,
                };
                routes.video.try_send(video).is_err() && gate.lost(now)
            }
            FrameVerdict::Skip => false,
            FrameVerdict::SkipAndRequest => true,
        };
        if request {
            self.request_keyframe();
        }
    }

    /// Demande une image clé au serveur (PLI) sur la piste vidéo reçue.
    fn request_keyframe(&mut self) {
        let Some(mid) = self.negotiation.mids().video_in else {
            return;
        };
        if let Some(mut writer) = self.rtc.writer(mid)
            && let Err(error) = writer.request_keyframe(None, KeyframeRequestKind::Pli)
        {
            tracing::debug!("demande d'image clé impossible : {error}");
        }
    }

    fn set_connected(&mut self, connected: bool) {
        self.connected.send_replace(connected);
        self.publish_sender_state();
    }

    /// Dit au fil d'encodage si une image peut partir.
    fn publish_sender_state(&self) {
        if let Some(signals) = &self.sender {
            let ready = self.negotiation.can_send_video(*self.connected.borrow());
            signals.ready.store(ready, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests;
