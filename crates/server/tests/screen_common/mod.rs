//! Outils des tests du relais d'écran : client WebRTC de la session
//! `screen` (str0m, H.264 108 profil `42e01f` avec son RTX 109, et Opus),
//! partageur et spectateur synthétiques. Le client tourne dans sa propre
//! tâche ; ses comptes sont lus par le test.

#![allow(dead_code)]

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{ClientMessage, MediaSession, ServerMessage, SessionDescription};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::voice_common::Member;

/// Type de charge H.264 et son RTX : ceux qu'accepte le serveur.
pub const H264_PT: u8 = 108;
pub const H264_RTX_PT: u8 = 109;
pub const H264_PROFILE: u32 = 0x42_e0_1f;

/// Marque de l'en-tête des images factices.
const VIDEO_MAGIC: &[u8; 4] = b"DVV|";

/// Taille d'une trame de son du partage (Opus stéréo, 128 kbit/s, 20 ms).
const AUDIO_BYTES: usize = 320;

/// Image H.264 factice (Annex B) : SPS, PPS et tranche IDR pour une image
/// clé, tranche ordinaire sinon. L'en-tête (partageur, numéro) est écrit
/// en hexadécimal ASCII pour ne jamais imiter un code de début (00 00 01).
pub fn video_frame(sharer: u64, sequence: u64, keyframe: bool, size: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(size);
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, b'S', b'P', b'S', b'!']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, b'P', b'P', b'S']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    } else {
        data.extend_from_slice(&[0, 0, 0, 1, 0x41]);
    }
    data.extend_from_slice(VIDEO_MAGIC);
    data.extend_from_slice(format!("{sharer:016x}|{sequence:016x}|").as_bytes());
    data.resize(size.max(data.len()), 0x5A);
    data
}

/// Partageur et numéro d'une image factice reçue, et si c'est une image clé.
pub fn read_video(data: &[u8]) -> Option<(u64, u64, bool)> {
    let start = data.windows(4).position(|window| window == VIDEO_MAGIC)? + 4;
    let text = std::str::from_utf8(data.get(start..start + 34)?).ok()?;
    let mut fields = text.split('|');
    let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
    let (sharer, sequence) = (next()?, next()?);
    let keyframe = data[..start]
        .windows(4)
        .any(|window| window[..3] == [0, 0, 1] && window[3] & 0x1F == 5);
    Some((sharer, sequence, keyframe))
}

/// Image reçue par un spectateur.
#[derive(Debug, Clone, Copy)]
pub struct Received {
    pub sharer: u64,
    pub sequence: u64,
    pub keyframe: bool,
    pub bytes: usize,
    pub at: Instant,
}

/// Comptes d'un client.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    /// Session établie (ICE et DTLS).
    pub connected: bool,
    /// Session fermée (fin reçue du serveur ou ICE perdu).
    pub closed: bool,
    /// Images reçues (spectateur).
    pub frames: Vec<Received>,
    /// Partageur de chaque trame de son reçue (spectateur).
    pub audio: Vec<u64>,
    /// Images envoyées : instant et taille (partageur).
    pub sent: Vec<(Instant, usize)>,
    /// Demandes d'image clé reçues du serveur (partageur).
    pub keyframe_requests: u64,
    /// Images clés envoyées (partageur).
    pub keyframes_sent: u64,
}

impl Stats {
    /// Octets reçus entre ces instants.
    pub fn received_between(&self, from: Instant, to: Instant) -> usize {
        self.frames
            .iter()
            .filter(|frame| frame.at >= from && frame.at < to)
            .map(|frame| frame.bytes)
            .sum()
    }

    /// Octets envoyés entre ces instants.
    pub fn sent_between(&self, from: Instant, to: Instant) -> usize {
        self.sent
            .iter()
            .filter(|(at, _)| *at >= from && *at < to)
            .map(|(_, bytes)| *bytes)
            .sum()
    }
}

/// Rôle du client dans la session `screen`.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// Envoie des images factices à `kbps`, 30 par seconde, et son son si
    /// `audio`. Image clé au départ et sur demande du serveur seulement.
    Sharer { user: u64, kbps: u32, audio: bool },
    /// Propose une piste vidéo et une piste audio en réception.
    Viewer,
}

/// Client de la session `screen`.
pub struct ScreenClient {
    answers: mpsc::Sender<String>,
    pub stats: Arc<Mutex<Stats>>,
    task: JoinHandle<()>,
}

impl ScreenClient {
    /// Prépare la session sur l'interface par laquelle `member` joint le
    /// serveur ; rend l'offre `sdp_offer` à envoyer.
    pub async fn start(member: &Member, part: Part) -> (Self, ClientMessage) {
        let local_ip = member.connection.local_addr().unwrap().ip();
        let media: &[(MediaKind, Direction)] = match part {
            Part::Sharer { audio: true, .. } => &[
                (MediaKind::Video, Direction::SendOnly),
                (MediaKind::Audio, Direction::SendOnly),
            ],
            Part::Sharer { audio: false, .. } => &[(MediaKind::Video, Direction::SendOnly)],
            Part::Viewer => &[
                (MediaKind::Video, Direction::RecvOnly),
                (MediaKind::Audio, Direction::RecvOnly),
            ],
        };
        let (session, offer) = Session::new(local_ip, media, part).await;
        let stats = Arc::clone(&session.stats);
        let (answers, inbox) = mpsc::channel(4);
        let task = tokio::spawn(session.run(inbox));
        let offer = ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new(offer).unwrap(),
        };
        (
            Self {
                answers,
                stats,
                task,
            },
            offer,
        )
    }

    /// Ouvre la session : envoie l'offre et passe la réponse du serveur.
    pub async fn open(member: &mut Member, part: Part) -> Self {
        let (client, offer) = Self::start(member, part).await;
        member.connection.send(offer).await.unwrap();
        let answer = member
            .expect(|message| {
                matches!(
                    message,
                    ServerMessage::SdpAnswer {
                        session: MediaSession::Screen,
                        ..
                    } | ServerMessage::Error { .. }
                )
            })
            .await;
        let ServerMessage::SdpAnswer { sdp, .. } = answer else {
            panic!("offre « écran » refusée : {answer:?}");
        };
        client.answers.send(sdp.into_inner()).await.unwrap();
        client
    }

    /// Copie des comptes.
    pub fn snapshot(&self) -> Stats {
        self.stats.lock().unwrap().clone()
    }

    /// Attend que `done` soit vrai ; `false` après `timeout`.
    pub async fn wait_until(&self, timeout: Duration, done: impl Fn(&Stats) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if done(&self.stats.lock().unwrap()) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        done(&self.stats.lock().unwrap())
    }

    /// Arrête le client ; rend ses comptes.
    pub async fn stop(self) -> Stats {
        drop(self.answers);
        self.task.await.unwrap();
        self.stats.lock().unwrap().clone()
    }
}

/// Session str0m du client et sa socket.
struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    part: Part,
    video: Mid,
    audio: Option<Mid>,
    connected: bool,
    wants_keyframe: bool,
    sequence: u64,
    audio_sequence: u64,
    stats: Arc<Mutex<Stats>>,
}

impl Session {
    async fn new(local_ip: IpAddr, media: &[(MediaKind, Direction)], part: Part) -> (Self, String) {
        let socket = UdpSocket::bind((local_ip, 0)).await.unwrap();
        let local = socket.local_addr().unwrap();
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PT),
            Some(Pt::from(H264_RTX_PT)),
            true,
            H264_PROFILE,
        );
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        let mut changes = rtc.sdp_api();
        let mids: Vec<Mid> = media
            .iter()
            .map(|(kind, direction)| changes.add_media(*kind, *direction, None, None, None))
            .collect();
        let (offer, pending) = changes.apply().unwrap();
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            part,
            video: mids[0],
            audio: mids.get(1).copied(),
            connected: false,
            wants_keyframe: true,
            sequence: 0,
            audio_sequence: 0,
            stats: Arc::default(),
        };
        (session, offer.to_sdp_string())
    }

    async fn run(mut self, mut answers: mpsc::Receiver<String>) {
        let mut buffer = vec![0u8; 2048];
        let mut video_tick = tokio::time::interval(Duration::from_micros(1_000_000 / 30));
        let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
        let (sharer, sends_audio) = match self.part {
            Part::Sharer { audio, .. } => (true, audio),
            Part::Viewer => (false, false),
        };
        loop {
            let deadline = self.poll();
            if !self.rtc.is_alive() {
                self.stats.lock().unwrap().closed = true;
                return;
            }
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let (length, source) = received.unwrap();
                    if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, &buffer[..length]) {
                        let _ = self.rtc.handle_input(Input::Receive(Instant::now(), receive));
                    }
                }
                answer = answers.recv() => match answer {
                    Some(sdp) => {
                        let answer = SdpAnswer::from_sdp_string(&sdp).unwrap();
                        let pending = self.pending.take().unwrap();
                        self.rtc.sdp_api().accept_answer(pending, answer).unwrap();
                    }
                    None => return,
                },
                _ = video_tick.tick(), if sharer => self.send_video(),
                _ = audio_tick.tick(), if sends_audio => self.send_audio(),
                () = tokio::time::sleep_until(deadline.into()) => {
                    let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
                }
            }
        }
    }

    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
        Instant::now() + Duration::from_millis(100)
    }

    fn on_event(&mut self, event: Event) {
        let mut stats = self.stats.lock().unwrap();
        match event {
            Event::Connected => {
                self.connected = true;
                stats.connected = true;
            }
            Event::KeyframeRequest(request) if request.mid == self.video => {
                self.wants_keyframe = true;
                stats.keyframe_requests += 1;
            }
            Event::MediaData(data) if data.mid == self.video => {
                if let Some((sharer, sequence, keyframe)) = read_video(&data.data) {
                    stats.frames.push(Received {
                        sharer,
                        sequence,
                        keyframe,
                        bytes: data.data.len(),
                        at: Instant::now(),
                    });
                }
            }
            Event::MediaData(data) if Some(data.mid) == self.audio => {
                let sharer = data.data.get(..8).and_then(|bytes| bytes.try_into().ok());
                if let Some(sharer) = sharer {
                    stats.audio.push(u64::from_be_bytes(sharer));
                }
            }
            _ => {}
        }
    }

    fn send_video(&mut self) {
        let Part::Sharer { user, kbps, .. } = self.part else {
            return;
        };
        if !self.connected {
            return;
        }
        let keyframe = std::mem::take(&mut self.wants_keyframe);
        let size = usize::try_from(kbps * 1000 / 8 / 30).unwrap() * if keyframe { 3 } else { 1 };
        let payload = video_frame(user, self.sequence, keyframe, size);
        let time = MediaTime::new(self.sequence * 3000, Frequency::NINETY_KHZ);
        self.sequence += 1;
        if write(&mut self.rtc, self.video, time, payload) {
            let mut stats = self.stats.lock().unwrap();
            stats.sent.push((Instant::now(), size));
            stats.keyframes_sent += u64::from(keyframe);
        }
    }

    fn send_audio(&mut self) {
        let (Part::Sharer { user, .. }, Some(mid), true) = (self.part, self.audio, self.connected)
        else {
            return;
        };
        let mut payload = user.to_be_bytes().to_vec();
        payload.resize(AUDIO_BYTES, 0xA5);
        let time = MediaTime::new(self.audio_sequence * 960, Frequency::FORTY_EIGHT_KHZ);
        self.audio_sequence += 1;
        write(&mut self.rtc, mid, time, payload);
    }
}

fn write(rtc: &mut Rtc, mid: Mid, time: MediaTime, payload: Vec<u8>) -> bool {
    let Some(writer) = rtc.writer(mid) else {
        return false;
    };
    let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
        return false;
    };
    writer.write(pt, Instant::now(), time, payload).is_ok()
}
