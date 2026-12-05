//! Chaîne de partage de bout en bout contre un vrai serveur, sur des ports
//! libres, avec les faux (`media::fake`) : mire, bip stéréo et OpenH264.

mod audio;
mod chain;
mod lifecycle;
mod memory;
mod negotiation;
mod proxy;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, Nickname, ServerMessage, SessionDescription,
    ShareAudio, UserId,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::fake::{OpenH264Decoder, OpenH264Encoder, TestPattern, psnr, read_pattern};
use super::{
    EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, PreparedShare, ScreenShare,
    ShareAudioSource, ShareInputs, ShareQuality, VideoEncoder, VideoFrame,
};
use crate::voice::IncomingFrame;
use crate::{ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect};
use proxy::LossyProxy;

/// Délai maximal des attentes de condition : large, pour qu'une machine
/// lente ou chargée (runner de CI à 2 cœurs, OpenH264 logiciel en 1080p)
/// mette plus de temps sans faire échouer le test. Aucune affirmation ne
/// compte ce qui arrive dans une fenêtre de temps fixe.
const WAIT: Duration = Duration::from_secs(30);

/// Taille de la mire : 1080p, ce que vise le partage par défaut (F121).
const FULL_HD: FrameSize = FrameSize::FULL_HD;

/// Taille réduite des tests à plusieurs partages ou à pertes : la mire, sa
/// relecture et OpenH264 tournent sur le processeur des tests, en parallèle
/// du test de latence de la voix, qui mesure du temps réel.
fn small() -> FrameSize {
    FrameSize::new(640, 360).unwrap()
}

/// Serveur avec un canal vocal « salon ».
async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
    )
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

/// Participant du salon, avec sa chaîne de partage.
struct Peer {
    connection: Connection,
    share: ScreenShare,
    /// Proxy à pertes entre la session `screen` et le serveur, s'il y en a.
    proxy: Option<LossyProxy>,
    /// Retard donné à chaque réponse SDP avant de la passer à la chaîne.
    answer_delay: Duration,
    /// Instant où la dernière réponse SDP a été passée à la chaîne.
    answered_at: Option<Instant>,
    /// Qualité des partages lancés par ce participant.
    quality: ShareQuality,
    _dir: TempDir,
}

impl Peer {
    /// Connecte `nickname`, le fait entrer dans le salon et prépare sa
    /// session `screen`.
    async fn join(server: &RunningServer, nickname: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
        let addr = server.local_addr();
        let request = ConnectRequest {
            address: ServerAddress::new(&addr.ip().to_string(), addr.port()).unwrap(),
            nickname: Nickname::new(nickname).unwrap(),
            password: None,
        };
        let mut known = KnownServers::load(dir.path()).unwrap();
        let connection = connect(&request, &identity, &mut known).await.unwrap();
        let channel_id = salon(&connection);
        let local_ip = connection.local_addr().unwrap().ip();
        let me = connection.welcome().user_id;
        let share = ScreenShare::open(local_ip, me).await.unwrap();
        let mut peer = Self {
            connection,
            share,
            proxy: None,
            answer_delay: Duration::ZERO,
            answered_at: None,
            quality: ShareQuality::default(),
            _dir: dir,
        };
        peer.request(ClientMessage::JoinVoice {
            channel_id,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await;
        peer
    }

    /// Envoie une requête et attend son `ack`.
    async fn request(&mut self, message: ClientMessage) {
        let id = self.connection.send(message).await.unwrap();
        let reply = self
            .expect(|message| {
                matches!(message, ServerMessage::Ack { request_id } if *request_id == id)
                    || matches!(message, ServerMessage::Error { request_id, .. } if *request_id == Some(id))
            })
            .await;
        assert!(
            matches!(reply, ServerMessage::Ack { .. }),
            "requête refusée : {reply:?}"
        );
    }

    fn id(&self) -> UserId {
        self.connection.welcome().user_id
    }

    /// Partage la mire étiquetée `tag`, avec ce son ; rend le son annoncé.
    async fn share_pattern(
        &mut self,
        size: FrameSize,
        tag: u8,
        audio: Box<dyn ShareAudioSource>,
    ) -> ShareAudio {
        let encoder = Box::new(OpenH264Encoder::default());
        let (announced, offer) = self.start_share(size, tag, audio, encoder).await;
        self.negotiate(offer).await;
        announced
    }

    /// Démarre la capture et annonce le partage ; rend le son annoncé et
    /// l'offre, pas encore envoyée.
    async fn start_share(
        &mut self,
        size: FrameSize,
        tag: u8,
        audio: Box<dyn ShareAudioSource>,
        encoder: Box<dyn VideoEncoder>,
    ) -> (ShareAudio, Option<ClientMessage>) {
        let inputs = ShareInputs {
            screen: Box::new(TestPattern::new(size, tag)),
            audio: Some(audio),
            encoder,
            quality: self.quality,
        };
        let prepared = PreparedShare::start(inputs).await.unwrap();
        let announced = prepared.audio();
        self.request(ClientMessage::StartShare {
            source: prepared.source(),
            audio: announced,
        })
        .await;
        let cap = self.connection.welcome().server.share_max_bitrate;
        let offer = self.share.start_sharing(prepared, cap).await.unwrap();
        (announced, offer)
    }

    /// Regarde `sharer` ; rend le son du partage reçu.
    async fn watch(&mut self, sharer: UserId) -> mpsc::Receiver<IncomingFrame> {
        let (offer, received) = self.start_watch(sharer).await;
        self.negotiate(offer).await;
        received
    }

    /// `watch_share`, puis branche le décodeur ; rend l'offre, pas encore
    /// envoyée, et le son du partage reçu.
    async fn start_watch(
        &mut self,
        sharer: UserId,
    ) -> (Option<ClientMessage>, mpsc::Receiver<IncomingFrame>) {
        let request = self.share.request_watch(sharer).await.unwrap();
        self.request(request).await;
        let (audio, received) = mpsc::channel(1_000);
        let decoder = Box::new(OpenH264Decoder::new().unwrap());
        let offer = self.share.watch(sharer, decoder, audio).await.unwrap();
        (offer, received)
    }

    /// Envoie l'offre et passe chaque réponse à la chaîne, jusqu'à ce qu'il
    /// n'y ait plus d'offre à faire.
    async fn negotiate(&mut self, mut offer: Option<ClientMessage>) {
        while let Some(message) = offer.take() {
            let id = self.connection.send(message).await.unwrap();
            self.share.offer_sent(id);
            let answer = self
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
            let answer = match (&self.proxy, answer) {
                (Some(proxy), ServerMessage::SdpAnswer { session, sdp }) => {
                    let sdp = proxy.rewrite(sdp.as_str());
                    ServerMessage::SdpAnswer {
                        session,
                        sdp: SessionDescription::new(sdp).unwrap(),
                    }
                }
                (_, answer) => answer,
            };
            assert!(
                matches!(answer, ServerMessage::SdpAnswer { .. }),
                "offre « écran » refusée : {answer:?}"
            );
            tokio::time::sleep(self.answer_delay).await;
            offer = self.share.handle_server_message(&answer).await.unwrap();
            self.answered_at = Some(Instant::now());
        }
    }

    /// Prochain message du serveur vérifiant `wanted`.
    async fn expect(&mut self, wanted: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
        tokio::time::timeout(WAIT, async {
            loop {
                let message = self.connection.next_message().await.unwrap();
                if wanted(&message) {
                    return message;
                }
            }
        })
        .await
        .expect("message attendu")
    }
}

fn salon(connection: &Connection) -> ChannelId {
    connection.welcome().server.channels[0].id
}

/// Image décodée relue : étiquette, numéro, taille et qualité.
#[derive(Debug, Clone, Copy)]
struct Seen {
    tag: u8,
    index: u32,
    size: FrameSize,
    psnr: f64,
}

/// Relit une image décodée et la compare à l'image envoyée.
fn seen(frame: &VideoFrame) -> Seen {
    let (tag, index) = read_pattern(frame);
    let sent = super::fake::pattern(frame.size(), tag, index);
    Seen {
        tag,
        index,
        size: frame.size(),
        psnr: psnr(&sent, frame),
    }
}

/// Images montées par `viewer` (chaque nouvelle image publiée), tant que
/// `more` le demande ; échoue après [`WAIT`]. `more` est aussi revu sans
/// nouvelle image : il peut attendre autre chose (paquets perdus).
async fn frames_while(viewer: &Peer, mut more: impl FnMut(&[Seen]) -> bool) -> Vec<Seen> {
    let mut frames = viewer.share.frames().expect("partage regardé");
    let deadline = Instant::now() + WAIT;
    let mut seen_frames = Vec::new();
    while more(&seen_frames) {
        assert!(
            Instant::now() < deadline,
            "attente trop longue : {} images vues",
            seen_frames.len()
        );
        if let Ok(changed) =
            tokio::time::timeout(Duration::from_millis(100), frames.changed()).await
        {
            changed.expect("fil de décodage arrêté");
            let frame: Option<Arc<VideoFrame>> = frames.borrow_and_update().clone();
            if let Some(frame) = frame {
                seen_frames.push(seen(&frame));
            }
        }
    }
    seen_frames
}

/// Attend que `viewer` ait monté `count` images ; les rend.
async fn frames_until(viewer: &Peer, count: usize) -> Vec<Seen> {
    frames_while(viewer, |seen| seen.len() < count).await
}

/// Attend la première image montée par `viewer`, qui doit venir du
/// partage étiqueté `tag` : une image d'un autre partage fait échouer le
/// test.
async fn first_frame_of(viewer: &Peer, tag: u8) -> Seen {
    let mut frames = viewer.share.frames().expect("partage regardé");
    tokio::time::timeout(WAIT, async {
        loop {
            frames.changed().await.unwrap();
            let frame = frames.borrow_and_update().clone();
            if let Some(frame) = frame {
                let seen = seen(&frame);
                assert_eq!(seen.tag, tag, "image d'un autre partage : {seen:?}");
                return seen;
            }
        }
    })
    .await
    .expect("image du partage attendue")
}

/// Encodeur de test qui compte les images qu'on lui fait encoder.
struct CountingEncoder {
    inner: OpenH264Encoder,
    encoded: Arc<AtomicUsize>,
}

impl CountingEncoder {
    fn new() -> (Self, Arc<AtomicUsize>) {
        let encoded = Arc::new(AtomicUsize::new(0));
        let encoder = Self {
            inner: OpenH264Encoder::default(),
            encoded: Arc::clone(&encoded),
        };
        (encoder, encoded)
    }
}

impl VideoEncoder for CountingEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        self.encoded.fetch_add(1, Ordering::Relaxed);
        self.inner.encode(frame, wanted)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.inner.set_target(target)
    }
}
