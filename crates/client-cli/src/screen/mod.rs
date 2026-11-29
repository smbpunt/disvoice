//! Partageur et spectateur synthétiques de la session `screen` (test de
//! charge, F117, F120) : un client str0m par session, sur sa propre socket
//! UDP, dans sa propre tâche. Réglé comme le client Disvoice : H.264 108
//! (profil `42e01f`) et son RTX 109, Opus.
//!
//! - Le partageur émet des images H.264 factices au débit voulu (image clé
//!   au départ et à chaque demande du serveur, trois fois plus grosse) et
//!   le son du partage (Opus factice à 128 kbit/s).
//! - Le spectateur propose une piste vidéo et une piste audio en réception
//!   et compte ce qu'il reçoit (`ViewerReport`).

mod report;

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_protocol::{ClientMessage, MediaSession, SessionDescription, UserId};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaData, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

pub(crate) use report::{ScreenReport, SharerReport, ViewerReport};

use crate::synthetic::{self, Header};

/// Type de charge H.264 et son RTX : ceux qu'accepte le serveur.
const H264_PT: u8 = 108;
const H264_RTX_PT: u8 = 109;
/// Constrained Baseline 3.1 : sans images B.
const H264_PROFILE: u32 = 0x42_e0_1f;

/// Une image clé pèse autant que trois images ordinaires.
const KEYFRAME_FACTOR: usize = 3;

/// Son du partage : Opus stéréo à 128 kbit/s, trames de 20 ms.
const SHARE_AUDIO_BYTES: usize = 128_000 / 8 / 50;

/// Taille du tampon de réception UDP.
const DATAGRAM_BUFFER: usize = 2048;

/// Attente maximale sans échéance.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Rôle d'une session `screen` synthétique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenRole {
    /// Partage à `kbps`, `fps` images par seconde, avec le son.
    Sharer { user: UserId, kbps: u32, fps: u32 },
    /// Regarde un partage.
    Viewer,
}

/// Session `screen` synthétique, dans sa tâche.
pub(crate) struct ScreenLink {
    answers: mpsc::Sender<String>,
    connected: watch::Receiver<bool>,
    task: JoinHandle<ScreenReport>,
}

impl ScreenLink {
    /// Prépare la session sur `local_ip` (adresse locale vers le serveur) ;
    /// rend l'offre `sdp_offer` à envoyer.
    pub(crate) async fn start(
        local_ip: IpAddr,
        role: ScreenRole,
    ) -> anyhow::Result<(Self, ClientMessage)> {
        let (connected_tx, connected) = watch::channel(false);
        let (session, offer) = Session::new(local_ip, role, connected_tx).await?;
        let (answers, inbox) = mpsc::channel(4);
        let task = tokio::spawn(session.run(inbox));
        let offer = ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new(offer).context("offre « écran » trop longue")?,
        };
        let link = Self {
            answers,
            connected,
            task,
        };
        Ok((link, offer))
    }

    /// Réponse du serveur à l'offre.
    pub(crate) async fn answer(&self, sdp: &SessionDescription) -> anyhow::Result<()> {
        self.answers
            .send(sdp.as_str().to_owned())
            .await
            .context("session « écran » fermée")
    }

    /// Suivi de l'établissement de la session (ICE et DTLS).
    pub(crate) fn connected(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Ferme la session ; rend son bilan.
    pub(crate) async fn finish(self) -> anyhow::Result<ScreenReport> {
        drop(self.answers);
        self.task.await.context("session « écran » interrompue")
    }
}

/// Session str0m et ses comptes.
struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    role: ScreenRole,
    video: Mid,
    audio: Mid,
    connected: watch::Sender<bool>,
    opened: Instant,
    wants_keyframe: bool,
    video_sequence: u64,
    audio_sequence: u64,
    sharer: SharerReport,
    viewer: ViewerReport,
}

impl Session {
    async fn new(
        local_ip: IpAddr,
        role: ScreenRole,
        connected: watch::Sender<bool>,
    ) -> anyhow::Result<(Self, String)> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let local = socket.local_addr()?;
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PT),
            Some(Pt::from(H264_RTX_PT)),
            true,
            H264_PROFILE,
        );
        let opened = Instant::now();
        let mut rtc = config.enable_opus(true, false).build(opened);
        rtc.add_local_candidate(Candidate::host(local, "udp")?);
        let direction = match role {
            ScreenRole::Sharer { .. } => Direction::SendOnly,
            ScreenRole::Viewer => Direction::RecvOnly,
        };
        let mut changes = rtc.sdp_api();
        let video = changes.add_media(MediaKind::Video, direction, None, None, None);
        let audio = changes.add_media(MediaKind::Audio, direction, None, None, None);
        let (offer, pending) = changes.apply().context("offre « écran » vide")?;
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            role,
            video,
            audio,
            connected,
            opened,
            wants_keyframe: true,
            video_sequence: 0,
            audio_sequence: 0,
            sharer: SharerReport::default(),
            viewer: ViewerReport::default(),
        };
        Ok((session, offer.to_sdp_string()))
    }

    async fn run(mut self, mut answers: mpsc::Receiver<String>) -> ScreenReport {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        let fps = match self.role {
            ScreenRole::Sharer { fps, .. } => fps.max(1),
            ScreenRole::Viewer => 1,
        };
        let sharing = matches!(self.role, ScreenRole::Sharer { .. });
        let mut video_tick = tokio::time::interval(Duration::from_secs(1) / fps);
        // Un partageur en retard ne rattrape pas en rafale : comme un encodeur.
        video_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
        while self.rtc.is_alive() {
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    if let Ok((length, source)) = received {
                        self.receive(source, &buffer[..length]);
                    }
                }
                answer = answers.recv() => match answer {
                    Some(sdp) => self.accept_answer(&sdp),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        self.poll();
                        break;
                    }
                },
                _ = video_tick.tick(), if sharing => self.send_video(),
                _ = audio_tick.tick(), if sharing => self.send_audio(),
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        let _ = self.connected.send(false);
        match self.role {
            ScreenRole::Sharer { .. } => ScreenReport::Sharer(self.sharer),
            ScreenRole::Viewer => ScreenReport::Viewer(self.viewer),
        }
    }

    fn accept_answer(&mut self, sdp: &str) {
        let accepted = SdpAnswer::from_sdp_string(sdp).ok().and_then(|answer| {
            let pending = self.pending.take()?;
            self.rtc.sdp_api().accept_answer(pending, answer).ok()
        });
        if accepted.is_none() {
            // Réponse illisible : la session ne s'établira pas, ce que
            // l'orchestrateur verra (client jamais prêt, aucune image).
            self.rtc.disconnect();
        }
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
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
                Err(_) => self.rtc.disconnect(),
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
            Event::KeyframeRequest(request) if request.mid == self.video => {
                self.wants_keyframe = true;
                self.sharer.keyframe_requests += 1;
            }
            Event::MediaData(data) => self.on_media(&data),
            _ => {}
        }
    }

    fn on_media(&mut self, data: &MediaData) {
        if data.mid == self.video {
            let now_us = synthetic::now_us();
            self.viewer
                .record_video(&data.data, self.opened, Instant::now(), now_us);
        } else if data.mid == self.audio {
            self.viewer.audio_frames += 1;
        }
    }

    fn send_video(&mut self) {
        let ScreenRole::Sharer { user, kbps, fps } = self.role else {
            return;
        };
        if !*self.connected.borrow() {
            return;
        }
        let keyframe = self.wants_keyframe;
        let plain = usize::try_from(kbps * 1000 / 8 / fps.max(1)).unwrap_or(usize::MAX);
        let size = if keyframe {
            plain.saturating_mul(KEYFRAME_FACTOR)
        } else {
            plain
        };
        let header = Header {
            sender: user.get(),
            sequence: self.video_sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode_video(header, keyframe, size);
        let ticks = 90_000 / u64::from(fps.max(1));
        let time = MediaTime::new(self.video_sequence * ticks, Frequency::NINETY_KHZ);
        if self.write(self.video, time, payload) {
            self.wants_keyframe = false;
            self.video_sequence += 1;
            self.sharer.frames += 1;
            self.sharer.keyframes += u64::from(keyframe);
            self.sharer.bytes += size as u64;
        }
    }

    fn send_audio(&mut self) {
        let ScreenRole::Sharer { user, .. } = self.role else {
            return;
        };
        if !*self.connected.borrow() {
            return;
        }
        let header = Header {
            sender: user.get(),
            sequence: self.audio_sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode(header, SHARE_AUDIO_BYTES);
        let time = MediaTime::new(self.audio_sequence * 960, Frequency::FORTY_EIGHT_KHZ);
        if self.write(self.audio, time, payload) {
            self.audio_sequence += 1;
        }
    }

    fn write(&mut self, mid: Mid, time: MediaTime, payload: Vec<u8>) -> bool {
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, Instant::now(), time, payload).is_ok()
    }
}
