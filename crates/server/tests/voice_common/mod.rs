//! Tools for the voice tests: server with two voice channels and a text
//! channel, message waiting, participant that emits fake frames.

#![allow(dead_code)]

mod music;
mod payload;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::{Connection, OutgoingFrame, ServerState, VoiceFrame, VoiceSession};
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, SelfVoice, ServerMessage, SharePolicy, UserId, VideoKind,
    VideoLimits, VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
    VoiceLeaveReason,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::common::{Client, config, config_with_admin, start_server};

use music::is_music_track;

pub use music::MusicHeard;
pub use payload::{payload_sender, payload_sequence, synthetic_payload};

/// Maximum wait time for a message.
pub const WAIT: Duration = Duration::from_secs(10);

/// Size of the fake frames: 20 ms at 64 kbit/s.
pub const FRAME_BYTES: usize = 160;

/// Frames to receive from another participant to say one hears them (half
/// a second).
pub const ENOUGH: usize = 25;

/// Maximum duration of an audio exchange.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(30);

/// Test channels: "salon" (voice), "autre" (voice, 96 kbit/s) and
/// "texte".
const CHANNELS: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"voice\"\nbitrate_kbps = 96\n\
                        [[channels]]\nname = \"texte\"\ntype = \"text\"\n";

/// `join_voice` to this channel, mic and headset open.
pub fn join(channel_id: ChannelId) -> ClientMessage {
    ClientMessage::JoinVoice {
        channel_id,
        self_voice: SelfVoice::Open,
    }
}

/// Full view of the share of `sharer`, with its sound, on the first slot.
pub fn full_view(sharer: UserId) -> VideoView {
    VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark(1),
        user_id: sharer,
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

/// Full view of the webcam of `user`, on the first slot of the webcams.
pub fn webcam_view(user: UserId) -> VideoView {
    VideoView {
        slot: VideoSlot::new(3).unwrap(),
        mark: ViewMark(2),
        user_id: user,
        kind: VideoKind::Webcam,
        version: ViewVersion::Full,
        audio: ViewAudio::Off,
    }
}

/// `set_video_views` with these views; none: watches nothing any more.
pub fn set_views(views: &[VideoView]) -> ClientMessage {
    ClientMessage::Video(VideoRequest::SetVideoViews {
        views: VideoViews::new(views.to_vec()).unwrap(),
    })
}

/// `set_video_limits`, from an admin.
pub fn set_limits(limits: VideoLimits) -> ClientMessage {
    ClientMessage::Video(VideoRequest::SetVideoLimits { limits })
}

/// Expected `voice_left` (F136).
pub fn left(user_id: UserId, channel_id: ChannelId, reason: VoiceLeaveReason) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id,
        channel_id,
        reason,
    }
}

/// Test server and its channels.
pub struct VoiceServer {
    pub server: RunningServer,
    pub data: TempDir,
    pub lobby: ChannelId,
    pub other: ChannelId,
    pub text: ChannelId,
}

/// Starts a server with the test channels.
pub async fn start() -> VoiceServer {
    launch(config(CHANNELS)).await
}

/// Starts a server with the test channels and these settings (TOML).
pub async fn start_with_settings(settings: &str) -> VoiceServer {
    launch(config(&format!("{settings}\n{CHANNELS}"))).await
}

/// Starts a server with the test channels, where `admin` is admin.
pub async fn start_with_admin(admin: &Client) -> VoiceServer {
    launch(config_with_admin(admin, CHANNELS)).await
}

/// The same, whose voice channels give this right to send a webcam (F469).
pub async fn start_with_webcam_right(admin: &Client, right: SharePolicy) -> VoiceServer {
    let word = match right {
        SharePolicy::Everyone => "everyone",
        SharePolicy::Admins => "admins",
        SharePolicy::Nobody => "nobody",
    };
    let voice = "type = \"voice\"\n";
    let channels = CHANNELS.replace(voice, &format!("{voice}webcam = \"{word}\"\n"));
    launch(config_with_admin(admin, &channels)).await
}

impl VoiceServer {
    /// Stops the server then restarts it on the same database (new
    /// ports); the channels keep their identifiers.
    pub async fn restart(self, admin: &Client) -> VoiceServer {
        let VoiceServer {
            server,
            data,
            lobby,
            other,
            text,
        } = self;
        server.shutdown().await;
        let server = start_server(config_with_admin(admin, CHANNELS), data.path()).await;
        VoiceServer {
            server,
            data,
            lobby,
            other,
            text,
        }
    }
}

async fn launch(config: disvoice_server::Config) -> VoiceServer {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config, data.path()).await;
    let probe = Client::new();
    let connection = probe
        .connect(server.local_addr(), "sonde", None)
        .await
        .unwrap();
    let id = |name: &str| {
        connection
            .welcome()
            .server
            .channels
            .iter()
            .find(|channel| channel.name.as_str() == name)
            .unwrap()
            .id
    };
    let (lobby, other, text) = (id("salon"), id("autre"), id("texte"));
    connection.close().await.unwrap();
    VoiceServer {
        server,
        data,
        lobby,
        other,
        text,
    }
}

/// Connected client, with its identity kept alive.
pub struct Member {
    pub client: Client,
    pub connection: Connection,
    pub user_id: UserId,
}

impl Member {
    /// Connects a new client.
    pub async fn connect(server: &VoiceServer, nickname: &str) -> Self {
        Self::connect_as(server, Client::new(), nickname).await
    }

    /// Connects an existing client (an admin, for example).
    pub async fn connect_as(server: &VoiceServer, client: Client, nickname: &str) -> Self {
        let connection = client
            .connect(server.server.local_addr(), nickname, None)
            .await
            .unwrap();
        let user_id = connection.welcome().user_id;
        Self {
            client,
            connection,
            user_id,
        }
    }

    /// Waits for a message that satisfies `wanted`; the others are ignored.
    pub async fn expect(&mut self, wanted: impl Fn(&ServerMessage) -> bool) -> ServerMessage {
        tokio::time::timeout(WAIT, async {
            loop {
                let message = self.connection.next_message().await.unwrap();
                if wanted(&message) {
                    return message;
                }
            }
        })
        .await
        .expect("expected message not received")
    }

    /// Sends a request and waits for its response: `Ok` for `ack`. The
    /// messages received before the response are lost.
    pub async fn request(&mut self, message: ClientMessage) -> Result<(), ErrorCode> {
        let id = self.connection.send(message).await.unwrap();
        match self
            .expect(|message| match message {
                ServerMessage::Ack { request_id } => *request_id == id,
                ServerMessage::Error { request_id, .. } => *request_id == Some(id),
                _ => false,
            })
            .await
        {
            ServerMessage::Error { error, .. } => Err(error),
            _ => Ok(()),
        }
    }
}

/// Voice participant: sends a frame every 20 ms and counts what it
/// receives, per speaker.
pub struct Speaker {
    pub member: Member,
    pub session: VoiceSession,
    pub state: ServerState,
    pub received: HashMap<UserId, usize>,
    /// Music received, in order.
    pub music: Vec<MusicHeard>,
    /// Tracks of music announced.
    pub music_tracks: usize,
    /// Holes in what was received of the others.
    pub missed: usize,
    /// Length of the last offer of the server.
    pub last_offer: usize,
    /// Next frame expected from each.
    expected: HashMap<UserId, u64>,
    sequence: u64,
}

impl Speaker {
    /// Connects a client and makes it enter `channel`.
    pub async fn join(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Self {
        Self::join_as(server, Client::new(), nickname, channel).await
    }

    /// Connects this client (an admin, a returning identity) and makes it
    /// enter `channel`.
    pub async fn join_as(
        server: &VoiceServer,
        client: Client,
        nickname: &str,
        channel: ChannelId,
    ) -> Self {
        let mut member = Member::connect_as(server, client, nickname).await;
        let state = ServerState::from_welcome(member.connection.welcome());
        let session = VoiceSession::join(&mut member.connection, channel)
            .await
            .unwrap();
        Self {
            member,
            session,
            state,
            received: HashMap::new(),
            music: Vec::new(),
            music_tracks: 0,
            missed: 0,
            last_offer: 0,
            expected: HashMap::new(),
            sequence: 0,
        }
    }

    /// Leaves the channel; the server closes its WebRTC session.
    pub async fn leave(&mut self) {
        self.member
            .request(ClientMessage::LeaveVoice)
            .await
            .unwrap();
    }

    /// Keeps the session alive until it is established (ICE and DTLS),
    /// so that later requests do not lose its signaling.
    pub async fn settle(&mut self) {
        let state = self.session.connection_state();
        self.run_until(RUN_TIMEOUT, |_| *state.borrow()).await;
        assert!(*state.borrow(), "voice session not established");
    }

    /// After `voice_moved` (F110): reopens a WebRTC session in the
    /// new channel, by an offer alone, without `join_voice`.
    pub async fn reopen(&mut self) {
        let local_ip = self.member.connection.local_addr().unwrap().ip();
        let (session, offer) = VoiceSession::start(local_ip).await.unwrap();
        self.member.connection.send(offer).await.unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Rejoins `channel` with a new WebRTC session.
    pub async fn rejoin(&mut self, channel: ChannelId) {
        let session = VoiceSession::join(&mut self.member.connection, channel)
            .await
            .unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Keeps the session alive (signaling, sending, receiving) until
    /// `done` is true or the delay expires.
    pub async fn run_until(&mut self, timeout: Duration, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + timeout;
        let mut ticker = tokio::time::interval(Duration::from_millis(20));
        while !done(self) && tokio::time::Instant::now() < deadline {
            tokio::select! {
                _ = ticker.tick() => self.send_next(),
                message = self.member.connection.next_message() => {
                    let message = message.unwrap();
                    self.state.apply(&message);
                    if let ServerMessage::SdpOffer { sdp, .. } = &message {
                        self.last_offer = sdp.as_str().len();
                    }
                    self.music_tracks += usize::from(is_music_track(&message));
                    if let Some(reply) = self.session.handle_server_message(&message).await.unwrap() {
                        self.member.connection.send(reply).await.unwrap();
                    }
                }
                frame = self.session.next_frame() => {
                    let frame = match frame.expect("voice session closed") {
                        VoiceFrame::Member(frame) => frame,
                        VoiceFrame::Music(frame) => {
                            self.music.push(MusicHeard::now(&frame));
                            continue;
                        }
                    };
                    assert_eq!(
                        payload_sender(&frame.payload),
                        Some(frame.user_id.get()),
                        "frame attributed to the wrong speaker"
                    );
                    assert_eq!(frame.payload.len(), FRAME_BYTES);
                    *self.received.entry(frame.user_id).or_default() += 1;
                    self.follow(frame.user_id, &frame.payload);
                }
                () = tokio::time::sleep_until(deadline) => {}
            }
        }
    }

    /// Waits for the end of the WebRTC session on the client side (closed by the
    /// server) while dropping the frames still on their way; `false` if it
    /// is still open after `timeout`.
    pub async fn wait_closed(&mut self, timeout: Duration) -> bool {
        tokio::time::timeout(timeout, async {
            while self.session.next_frame().await.is_some() {}
        })
        .await
        .is_ok()
    }

    /// Counts what is missing before this frame of `speaker`.
    fn follow(&mut self, speaker: UserId, payload: &[u8]) {
        let sequence = payload_sequence(payload).unwrap();
        let expected = self.expected.insert(speaker, sequence + 1);
        self.missed += usize::from(expected.is_some_and(|expected| expected != sequence));
    }

    fn send_next(&mut self) {
        let payload = synthetic_payload(self.member.user_id, self.sequence);
        let frame = OutgoingFrame {
            sequence: self.sequence,
            payload,
        };
        // Queue full: frame lost, as in live, before it was ever sent.
        if self.session.send_frame(frame).is_ok() {
            self.sequence += 1;
        }
    }
}

/// Alice talks with bob until having heard them enough.
pub async fn converse(alice: &mut Speaker, bob: &mut Speaker) {
    let bob_id = bob.member.user_id;
    let heard = AtomicBool::new(false);
    tokio::join!(
        alice.run_until(RUN_TIMEOUT, |speaker| {
            let enough = speaker.received.get(&bob_id).copied().unwrap_or(0) >= ENOUGH;
            heard.store(enough, Ordering::SeqCst);
            enough
        }),
        bob.run_until(RUN_TIMEOUT, |_| heard.load(Ordering::SeqCst)),
    );
    assert!(
        heard.load(Ordering::SeqCst),
        "alice does not hear bob: {:?}",
        alice.received
    );
}
