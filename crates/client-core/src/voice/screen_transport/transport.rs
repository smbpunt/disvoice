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

use super::tracks::Mids;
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
    pending: Option<SdpPendingOffer>,
    wanted: ScreenTracks,
    mids: Mids,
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
            wanted: ScreenTracks::default(),
            mids: Mids::default(),
            sender: None,
            viewer: None,
            gate: None,
            connected,
        })
    }

    /// Ajoute aux pistes voulues ; rend une offre s'il en manque et
    /// qu'aucune offre n'attend.
    fn want(&mut self, tracks: ScreenTracks) -> Result<Option<String>, VoiceError> {
        self.wanted = self.wanted.union(tracks);
        if self.pending.is_some() {
            return Ok(None);
        }
        let missing = self.mids.missing(self.wanted);
        if missing.is_empty() {
            return Ok(None);
        }
        let mut changes = self.rtc.sdp_api();
        for (kind, direction) in missing {
            let mid = changes.add_media(kind, direction, None, None, None);
            self.mids.assign(kind, direction, mid);
        }
        let (offer, pending) = changes
            .apply()
            .ok_or_else(|| VoiceError::Rtc("offre « écran » vide".into()))?;
        self.pending = Some(pending);
        Ok(Some(offer.to_sdp_string()))
    }

    fn accept_answer(&mut self, sdp: &str) -> Result<Option<String>, VoiceError> {
        let answer = SdpAnswer::from_sdp_string(sdp).map_err(VoiceError::sdp)?;
        let pending = self
            .pending
            .take()
            .ok_or_else(|| VoiceError::Sdp("réponse sans offre en attente".into()))?;
        self.rtc
            .sdp_api()
            .accept_answer(pending, answer)
            .map_err(VoiceError::sdp)?;
        self.want(ScreenTracks::default())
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
                    Some(command) => self.execute(command),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        // Laisse partir la fin de session (DTLS).
                        self.poll();
                        break;
                    }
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
            Command::Video(frame) => self.write_video(frame),
            Command::Audio(frame) => self.write_audio(frame),
            Command::Sender(signals) => {
                if let Some(signals) = &signals {
                    let connected = *self.connected.borrow();
                    signals.connected.store(connected, Ordering::Relaxed);
                }
                self.sender = signals;
            }
            Command::Viewer(routes) => self.viewer = routes,
            Command::Watch(sharer) => self.gate = sharer.map(WatchGate::new),
            Command::DecodeFailed => {
                if let Some(gate) = &mut self.gate
                    && gate.lost(Instant::now())
                {
                    self.request_keyframe();
                }
            }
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

    /// Envoie une image sur la piste vidéo émise, horodatée à 90 kHz.
    fn write_video(&mut self, frame: EncodedFrame) {
        let Some(mid) = self.mids.video_out else {
            return;
        };
        let ticks = frame.timestamp().as_micros() as u64 * VIDEO_CLOCK / 1_000_000;
        let time = MediaTime::new(ticks, Frequency::NINETY_KHZ);
        self.write(mid, time, frame.into_data());
    }

    /// Envoie une trame du son du partage.
    fn write_audio(&mut self, frame: OutgoingFrame) {
        let Some(mid) = self.mids.audio_out else {
            return;
        };
        let time = MediaTime::new(
            frame.sequence.wrapping_mul(SAMPLES_PER_FRAME),
            Frequency::FORTY_EIGHT_KHZ,
        );
        self.write(mid, time, frame.payload);
    }

    /// Écrit sur une piste émise. Avant la connexion, l'écriture est
    /// perdue, comme le serait du média en direct.
    fn write(&mut self, mid: Mid, time: MediaTime, payload: Vec<u8>) {
        let Some(writer) = self.rtc.writer(mid) else {
            return;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return;
        };
        if let Err(error) = writer.write(pt, Instant::now(), time, payload) {
            tracing::debug!("média non envoyé (écran) : {error}");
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
            Event::KeyframeRequest(request) if Some(request.mid) == self.mids.video_out => {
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
        if Some(data.mid) == self.mids.audio_in {
            let frame = IncomingFrame {
                user_id: gate.sharer(),
                rtp_time: data.time.numer(),
                payload: data.data,
            };
            // Moteur audio en retard : la trame est perdue.
            let _ = routes.audio.try_send(frame);
            return;
        }
        if Some(data.mid) != self.mids.video_in {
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
        let Some(mid) = self.mids.video_in else {
            return;
        };
        if let Some(mut writer) = self.rtc.writer(mid)
            && let Err(error) = writer.request_keyframe(None, KeyframeRequestKind::Pli)
        {
            tracing::debug!("demande d'image clé impossible : {error}");
        }
    }

    fn set_connected(&mut self, connected: bool) {
        let _ = self.connected.send(connected);
        if let Some(signals) = &self.sender {
            signals.connected.store(connected, Ordering::Relaxed);
        }
    }
}
