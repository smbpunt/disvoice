//! End-to-end share chain against a real server, on free ports,
//! with the fakes (`media::fake`): pattern, stereo beep and OpenH264.

mod audio;
mod chain;
mod codecs;
mod filming;
mod lifecycle;
mod memory;
mod mosaic;
mod negotiation;
mod proxy;
mod replace;
mod several;
mod wanted;
mod watching;
mod webcams;

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, Nickname, ServerMessage, SessionDescription,
    ShareAudio, UserId, VideoEvent, WantedVersions,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;

use super::fake::TestPattern;
use super::views::ViewList;
use super::{FrameSize, PreparedShare, ScreenShare, ShareAudioSource, ShareInputs, ShareQuality};
use crate::{ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect};
use codecs::TestCodecs;
use proxy::LossyProxy;
use watching::{first_frame_of, frames_until, frames_while};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../server/tests/open_defaults.toml");

/// Maximum delay of condition waits: wide, so that a slow or loaded
/// machine (2-core CI runner, software OpenH264 at 1080p)
/// takes longer without failing the test. No assertion
/// counts what arrives within a fixed time window.
const WAIT: Duration = Duration::from_secs(30);

/// Size of the pattern: 1080p, what the default share targets (F121).
const FULL_HD: FrameSize = FrameSize::FULL_HD;

/// Reduced size of the tests with several shares or with losses: the pattern, its
/// readback and OpenH264 run on the tests' processor, in parallel
/// with the voice latency test, which measures real time.
fn small() -> FrameSize {
    FrameSize::new(640, 360).unwrap()
}

/// Server with a "lounge" voice channel.
async fn server(data: &TempDir) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"Test\"\nmax_users = 10\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"),
    )
    .unwrap();
    start(ServerOptions::new(config, data.path().to_path_buf()))
        .await
        .unwrap()
}

/// Participant of the lounge, with their share chain.
struct Peer {
    connection: Connection,
    share: ScreenShare,
    /// What this participant watches.
    views: ViewList,
    /// Versions of their share the server last asked for.
    wanted: WantedVersions,
    /// Lossy proxy between the `screen` session and the server, if there is one.
    proxy: Option<LossyProxy>,
    /// Delay given to each SDP answer before passing it to the chain.
    answer_delay: Duration,
    /// Instant when the last SDP answer was passed to the chain.
    answered_at: Option<Instant>,
    /// Quality of the shares started by this participant.
    quality: ShareQuality,
    /// Codecs of the videos this participant watches.
    decoders: Arc<TestCodecs>,
    _dir: TempDir,
}

impl Peer {
    /// Connects `nickname`, has it enter the lounge and prepares its
    /// `screen` session.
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
            views: ViewList::default(),
            wanted: WantedVersions::default(),
            proxy: None,
            answer_delay: Duration::ZERO,
            answered_at: None,
            quality: ShareQuality::default(),
            decoders: Arc::default(),
            _dir: dir,
        };
        peer.request(ClientMessage::JoinVoice {
            channel_id,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await;
        peer
    }

    /// Sends a request and waits for its `ack`.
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
            "request refused: {reply:?}"
        );
    }

    fn id(&self) -> UserId {
        self.connection.welcome().user_id
    }

    /// Shares the pattern labelled `tag`, with this sound; returns the announced sound.
    async fn share_pattern(
        &mut self,
        size: FrameSize,
        tag: u8,
        audio: Box<dyn ShareAudioSource>,
    ) -> ShareAudio {
        let codecs = Arc::default();
        let (announced, offer) = self.start_share(size, tag, audio, codecs).await;
        self.negotiate(offer).await;
        announced
    }

    /// Starts the capture and announces the share; returns the announced sound and
    /// the offer, not yet sent.
    async fn start_share(
        &mut self,
        size: FrameSize,
        tag: u8,
        audio: Box<dyn ShareAudioSource>,
        codecs: Arc<TestCodecs>,
    ) -> (ShareAudio, Option<ClientMessage>) {
        let inputs = ShareInputs {
            screen: Box::new(TestPattern::new(size, tag)),
            audio: Some(audio),
            codecs,
            quality: self.quality,
        };
        self.share(PreparedShare::start(inputs).await.unwrap())
            .await
    }

    /// Announces this source and starts its share; returns the announced
    /// sound and the offer, not yet sent.
    async fn share(&mut self, prepared: PreparedShare) -> (ShareAudio, Option<ClientMessage>) {
        self.wanted = WantedVersions::default();
        let announced = prepared.audio();
        self.request(ClientMessage::StartShare {
            source: prepared.source(),
            audio: announced,
        })
        .await;
        let limits = self.connection.welcome().server.video_limits;
        let wanted = self.wanted.clone();
        let started = self.share.start_sharing(prepared, limits, wanted).await;
        let offer = started.unwrap();
        (announced, offer)
    }

    /// Sends the offer and passes each answer to the chain, until there is
    /// no offer left to make.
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
                "\"screen\" offer refused: {answer:?}"
            );
            tokio::time::sleep(self.answer_delay).await;
            offer = self.share.handle_server_message(&answer).await.unwrap();
            self.answered_at = Some(Instant::now());
        }
    }

    /// Next server message satisfying `wanted`. On the way, the chain is told
    /// which versions to send, as the client does.
    async fn expect(&mut self, wanted: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
        tokio::time::timeout(WAIT, async {
            loop {
                let message = self.connection.next_message().await.unwrap();
                if let ServerMessage::Video(VideoEvent::VideoVersionsWanted { versions, .. }) =
                    &message
                {
                    self.wanted = versions.clone();
                    let next = self.share.handle_server_message(&message).await;
                    assert!(next.unwrap().is_none(), "no renegotiation");
                }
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
