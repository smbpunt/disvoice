//! Outils des tests du relais d'écran : client WebRTC de la session
//! `screen` (str0m, H.264 108 profil `42e01f` avec son RTX 109, et Opus),
//! partageur et spectateur synthétiques. Le client tourne dans sa propre
//! tâche (`session`) ; ses comptes sont lus par le test.

#![allow(dead_code)]

mod session;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, ServerMessage, SessionDescription, ShareAudio,
    ShareSource, UserId,
};
use str0m::media::{Direction, MediaKind};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::voice_common::{Member, VoiceServer};
use session::{Renegotiation, Session};

/// Type de charge H.264 accepté par le serveur (copie de `voice::sdp`,
/// interne au serveur ; à prendre dans `crates/protocol` en T27).
pub const H264_PT: u8 = 108;
/// Type de charge RTX de la vidéo H.264.
pub const H264_RTX_PT: u8 = 109;
/// Profil H.264 accepté : Constrained Baseline 3.1.
pub const H264_PROFILE: u32 = 0x42_e0_1f;

/// Délai maximal des attentes de média.
pub const MEDIA_WAIT: Duration = Duration::from_secs(10);

/// Débit des partageurs de test, sous le plafond par défaut.
pub const KBPS: u32 = 2000;

/// Membre connecté et assis dans `channel`, sans session vocale WebRTC.
pub async fn seated(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Member {
    let mut member = Member::connect(server, nickname).await;
    let join = ClientMessage::JoinVoice {
        channel_id: channel,
    };
    member.request(join).await.unwrap();
    member
}

/// Annonce un partage et ouvre sa session `screen`, établie au retour.
pub async fn share(member: &mut Member, kbps: u32, audio: bool) -> ScreenClient {
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: if audio {
            ShareAudio::WithAudio
        } else {
            ShareAudio::Silent
        },
    };
    member.request(start).await.unwrap();
    let part = Part::Sharer {
        user: member.user_id.get(),
        kbps,
        audio,
    };
    let client = ScreenClient::open(member, part).await;
    assert!(
        client.wait_until(MEDIA_WAIT, |stats| stats.connected).await,
        "session du partageur non établie"
    );
    client
}

/// Regarde le partage de `sharer` et ouvre sa session `screen`.
pub async fn watch(member: &mut Member, sharer: UserId) -> ScreenClient {
    let watch = ClientMessage::WatchShare { user_id: sharer };
    member.request(watch).await.unwrap();
    ScreenClient::open(member, Part::Viewer).await
}

/// Images reçues de `sharer`.
pub fn frames_from(stats: &Stats, sharer: UserId) -> usize {
    stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == sharer.get())
        .count()
}

/// Après chaque trou dans les numéros d'images reçues, le flux reprend
/// par une image clé ; rend le nombre de trous.
pub fn assert_resumes_on_keyframes(frames: &[Received]) -> usize {
    let mut gaps = 0;
    for pair in frames.windows(2) {
        if pair[1].sequence != pair[0].sequence + 1 {
            gaps += 1;
            assert!(pair[1].keyframe, "reprise sans image clé : {pair:?}");
        }
    }
    gaps
}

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
    /// Partageur qui l'a envoyée.
    pub sharer: u64,
    /// Numéro de l'image chez le partageur (consécutifs à l'envoi).
    pub sequence: u64,
    /// Image clé.
    pub keyframe: bool,
    /// Taille, en octets.
    pub bytes: usize,
    /// Instant de réception.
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
    Sharer {
        /// Identifiant du partageur, écrit dans chaque image.
        user: u64,
        /// Débit des images ordinaires (une image clé pèse trois fois plus).
        kbps: u32,
        /// Envoie aussi le son du partage.
        audio: bool,
    },
    /// Propose une piste vidéo et une piste audio en réception.
    Viewer,
}

/// Client de la session `screen`.
pub struct ScreenClient {
    answers: mpsc::Sender<String>,
    offers: mpsc::Sender<Renegotiation>,
    /// Comptes du client, tenus par sa tâche.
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
        let (offers, renegotiations) = mpsc::channel(1);
        let task = tokio::spawn(session.run(inbox, renegotiations));
        let offer = ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp: SessionDescription::new(offer).unwrap(),
        };
        (
            Self {
                answers,
                offers,
                stats,
                task,
            },
            offer,
        )
    }

    /// Ouvre la session : envoie l'offre et passe la réponse du serveur.
    pub async fn open(member: &mut Member, part: Part) -> Self {
        let (client, offer) = Self::start(member, part).await;
        client.negotiate(member, offer).await;
        client
    }

    /// Renégocie la session ouverte en y ajoutant ces pistes (un partageur
    /// qui se met à regarder, par exemple).
    pub async fn renegotiate(&self, member: &mut Member, media: &[(MediaKind, Direction)]) {
        let (reply, offer) = oneshot::channel();
        let request = Renegotiation {
            media: media.to_vec(),
            reply,
        };
        self.offers.send(request).await.unwrap();
        let sdp = SessionDescription::new(offer.await.unwrap()).unwrap();
        let offer = ClientMessage::SdpOffer {
            session: MediaSession::Screen,
            sdp,
        };
        self.negotiate(member, offer).await;
    }

    /// Envoie une offre et passe la réponse du serveur à la session.
    async fn negotiate(&self, member: &mut Member, offer: ClientMessage) {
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
        self.answers.send(sdp.into_inner()).await.unwrap();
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
