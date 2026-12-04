//! Chaîne de partage de bout en bout contre un vrai serveur, sur des ports
//! libres, avec les faux (`media::fake`) : mire, bip stéréo et OpenH264.

mod chain;
mod proxy;

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, Nickname, ServerMessage, SessionDescription, UserId,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::fake::{OpenH264Decoder, OpenH264Encoder, TestPattern, psnr, read_pattern};
use super::{
    FrameSize, PreparedShare, ScreenShare, ShareAudioSource, ShareInputs, ShareQuality, VideoFrame,
};
use crate::voice::IncomingFrame;
use crate::{ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect};
use proxy::LossyProxy;

/// Délai maximal des attentes.
const WAIT: Duration = Duration::from_secs(20);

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
            _dir: dir,
        };
        peer.request(ClientMessage::JoinVoice { channel_id }).await;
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

    /// Partage la mire étiquetée `tag`, avec ce son.
    async fn share_pattern(&mut self, size: FrameSize, tag: u8, audio: Box<dyn ShareAudioSource>) {
        let inputs = ShareInputs {
            screen: Box::new(TestPattern::new(size, tag)),
            audio: Some(audio),
            encoder: Box::new(OpenH264Encoder::default()),
            quality: ShareQuality::default(),
        };
        let prepared = PreparedShare::start(inputs).await.unwrap();
        self.request(ClientMessage::StartShare {
            source: prepared.source(),
            audio: prepared.audio(),
        })
        .await;
        let cap = self.connection.welcome().server.share_max_bitrate;
        let offer = self.share.start_sharing(prepared, cap).await.unwrap();
        self.negotiate(offer).await;
    }

    /// Regarde `sharer` ; rend le son du partage reçu.
    async fn watch(&mut self, sharer: UserId) -> mpsc::Receiver<IncomingFrame> {
        self.request(ClientMessage::WatchShare { user_id: sharer })
            .await;
        let (audio, received) = mpsc::channel(1_000);
        let decoder = Box::new(OpenH264Decoder::new().unwrap());
        let offer = self.share.watch(sharer, decoder, audio).await.unwrap();
        self.negotiate(offer).await;
        received
    }

    /// Envoie l'offre et passe chaque réponse à la chaîne, jusqu'à ce qu'il
    /// n'y ait plus d'offre à faire.
    async fn negotiate(&mut self, mut offer: Option<ClientMessage>) {
        while let Some(message) = offer.take() {
            self.connection.send(message).await.unwrap();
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
            offer = self.share.handle_server_message(&answer).await.unwrap();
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

/// Image décodée relue : étiquette, numéro et qualité.
#[derive(Debug, Clone, Copy)]
struct Seen {
    tag: u8,
    index: u32,
    psnr: f64,
}

/// Relit une image décodée et la compare à l'image envoyée.
fn seen(frame: &VideoFrame) -> Seen {
    let (tag, index) = read_pattern(frame);
    let sent = super::fake::pattern(frame.size(), tag, index);
    Seen {
        tag,
        index,
        psnr: psnr(&sent, frame),
    }
}

/// Images décodées par `viewer` pendant `duration` (chaque nouvelle image
/// publiée).
async fn watch_frames(viewer: &Peer, duration: Duration) -> Vec<Seen> {
    let mut frames = viewer.share.frames().expect("partage regardé");
    let deadline = Instant::now() + duration;
    let mut seen_frames = Vec::new();
    // `timeout_at` rend une image prête même après l'échéance : l'échéance
    // est vérifiée à part, sinon un relecteur plus lent que le flux ne
    // s'arrêterait jamais.
    while Instant::now() < deadline
        && let Ok(Ok(())) = tokio::time::timeout_at(deadline.into(), frames.changed()).await
    {
        let frame: Option<Arc<VideoFrame>> = frames.borrow_and_update().clone();
        if let Some(frame) = frame {
            seen_frames.push(seen(&frame));
        }
    }
    seen_frames
}

/// Attend la première image de l'étiquette `tag` chez `viewer`.
async fn first_frame_of(viewer: &Peer, tag: u8) -> Seen {
    let mut frames = viewer.share.frames().expect("partage regardé");
    tokio::time::timeout(WAIT, async {
        loop {
            frames.changed().await.unwrap();
            let frame = frames.borrow_and_update().clone();
            if let Some(frame) = frame {
                let seen = seen(&frame);
                if seen.tag == tag {
                    return seen;
                }
            }
        }
    })
    .await
    .expect("image du partage attendue")
}
