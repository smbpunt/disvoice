//! Tools for the voice tests: server with two voice channels and a text
//! channel, message waiting, participant that emits fake frames.

#![allow(dead_code, unused_imports)]

mod payload;
mod speaker;

use std::time::Duration;

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, SelfVoice, ServerMessage, SharePolicy, UserId, VideoKind,
    VideoLimits, VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
    VoiceLeaveReason,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::common::{Client, config, config_with_admin, start_server};

pub use payload::{payload_sender, payload_sequence, synthetic_payload};
pub use speaker::{Speaker, converse};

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
