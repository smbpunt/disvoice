//! End-to-end share chain against a real server, on free ports,
//! with the fakes (`media::fake`): pattern, stereo beep and OpenH264.

mod audio;
mod chain;
mod lifecycle;
mod memory;
mod negotiation;
mod proxy;
mod wanted;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, Nickname, ServerMessage, SessionDescription,
    ShareAudio, UserId, VideoEvent, WantedVersions,
};
use disvoice_server::{Config, RunningServer, ServerOptions, start};
use tempfile::TempDir;
use tokio::sync::mpsc;

use super::fake::{OpenH264Decoder, OpenH264Encoder, TestPattern, psnr, read_pattern};
use super::views::ViewList;
use super::{
    EncodedFrame, EncoderTarget, FrameKind, FrameSize, MediaError, PreparedShare, ScreenShare,
    ShareAudioSource, ShareInputs, ShareQuality, VideoEncoder, VideoFrame,
};
use crate::voice::IncomingFrame;
use crate::{ConnectRequest, Connection, Identity, KnownServers, ServerAddress, connect};
use proxy::LossyProxy;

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
        "name = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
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
        let encoder = Box::new(OpenH264Encoder::default());
        let (announced, offer) = self.start_share(size, tag, audio, encoder).await;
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
        encoder: Box<dyn VideoEncoder>,
    ) -> (ShareAudio, Option<ClientMessage>) {
        let inputs = ShareInputs {
            screen: Box::new(TestPattern::new(size, tag)),
            audio: Some(audio),
            encoder,
            quality: self.quality,
        };
        let prepared = PreparedShare::start(inputs).await.unwrap();
        self.wanted = WantedVersions::default();
        let announced = prepared.audio();
        self.request(ClientMessage::StartShare {
            source: prepared.source(),
            audio: announced,
        })
        .await;
        let cap = self.connection.welcome().server.video_limits.share_bitrate;
        let wanted = self.wanted.clone();
        let started = self.share.start_sharing(prepared, cap, wanted).await;
        let offer = started.unwrap();
        (announced, offer)
    }

    /// Watches `sharer`; returns the received share sound.
    async fn watch(&mut self, sharer: &mut Peer) -> mpsc::Receiver<IncomingFrame> {
        let (offer, received) = self.start_watch(sharer).await;
        self.negotiate(offer).await;
        received
    }

    /// `set_video_views`, which the sharer follows, then plugs in the
    /// decoder; returns the offer, not yet sent, and the received share
    /// sound.
    async fn start_watch(
        &mut self,
        sharer: &mut Peer,
    ) -> (Option<ClientMessage>, mpsc::Receiver<IncomingFrame>) {
        self.ask_view(Some(sharer.id())).await;
        sharer.follow_wanted().await;
        let sharer = sharer.id();
        let (audio, received) = mpsc::channel(1_000);
        let decoder = Box::new(OpenH264Decoder::new().unwrap());
        let offer = self.share.watch(sharer, decoder, audio).await.unwrap();
        (offer, received)
    }

    /// List of views with the share of `sharer` alone, or nothing: sent and
    /// accepted.
    async fn ask_view(&mut self, sharer: Option<UserId>) {
        self.share.await_view().await.unwrap();
        self.views.watch(sharer);
        let (number, message) = self.views.next().expect("list to send");
        self.request(message).await;
        assert!(self.views.accepted(number));
    }

    /// Waits for the next `video_versions_wanted`: [`Self::expect`] passes it
    /// to the chain.
    async fn follow_wanted(&mut self) {
        self.expect(|message| {
            matches!(
                message,
                ServerMessage::Video(VideoEvent::VideoVersionsWanted { .. })
            )
        })
        .await;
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

/// Decoded image read back: label, number, size and quality.
#[derive(Debug, Clone, Copy)]
struct Seen {
    tag: u8,
    index: u32,
    size: FrameSize,
    psnr: f64,
}

/// Reads back a decoded image and compares it with the sent image.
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

/// Images mounted by `viewer` (each new published image), as long as
/// `more` asks for it; fails after [`WAIT`]. `more` is also rechecked without a
/// new image: it may be waiting for something else (lost packets).
async fn frames_while(viewer: &Peer, mut more: impl FnMut(&[Seen]) -> bool) -> Vec<Seen> {
    let mut frames = viewer.share.frames().expect("watched share");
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
            changed.expect("decoding thread stopped");
            let frame: Option<Arc<VideoFrame>> = frames.borrow_and_update().clone();
            if let Some(frame) = frame {
                seen_frames.push(seen(&frame));
            }
        }
    }
    seen_frames
}

/// Waits until `viewer` has mounted `count` images; returns them.
async fn frames_until(viewer: &Peer, count: usize) -> Vec<Seen> {
    frames_while(viewer, |seen| seen.len() < count).await
}

/// Waits for the first image mounted by `viewer`, which must come from the
/// share labelled `tag`: an image from another share fails the
/// test.
async fn first_frame_of(viewer: &Peer, tag: u8) -> Seen {
    let mut frames = viewer.share.frames().expect("watched share");
    tokio::time::timeout(WAIT, async {
        loop {
            frames.changed().await.unwrap();
            let frame = frames.borrow_and_update().clone();
            if let Some(frame) = frame {
                let seen = seen(&frame);
                assert_eq!(seen.tag, tag, "image from another share: {seen:?}");
                return seen;
            }
        }
    })
    .await
    .expect("share image expected")
}

/// Test encoder that counts the images it is made to encode.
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
