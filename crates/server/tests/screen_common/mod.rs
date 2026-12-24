//! Tools for the screen relay tests: WebRTC client of the `screen`
//! session (str0m, H.264 108 profile `42e01f` with its RTX 109, and Opus),
//! synthetic sharer and viewer. The client runs in its own
//! task (`session`); its counts are read by the test.

#![allow(dead_code)]

pub mod frames;
mod marks;
mod session;
mod weather;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, OfferSession, OfferedTrack, OfferedTracks,
    ServerMessage, SessionDescription, ShareAudio, ShareSource, TrackRole, UserId, VideoEvent,
    VideoVersion,
};
use str0m::media::{Direction, MediaKind};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::voice_common::{Member, VoiceServer, full_view, set_views};
use frames::Stats;
use session::{Renegotiation, Session};

pub use disvoice_protocol::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE};

/// Maximum delay of media waits.
pub const MEDIA_WAIT: Duration = Duration::from_secs(10);

/// Bitrate of the test sharers, under the default cap.
pub const KBPS: u32 = 2000;

/// Member connected and seated in `channel`, without WebRTC voice session.
pub async fn seated(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Member {
    let mut member = Member::connect(server, nickname).await;
    let join = ClientMessage::JoinVoice {
        channel_id: channel,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    member.request(join).await.unwrap();
    member
}

/// Announces a share and opens its `screen` session, established on return:
/// the full version alone, 30 pictures per second.
pub async fn share(member: &mut Member, kbps: u32, audio: bool) -> ScreenClient {
    let sharing = Sharing {
        kbps,
        audio,
        light: false,
        fps: 30,
    };
    share_as(member, sharing).await
}

/// Announces this share and opens its `screen` session, established on
/// return.
pub async fn share_as(member: &mut Member, sharing: Sharing) -> ScreenClient {
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: if sharing.audio {
            ShareAudio::WithAudio
        } else {
            ShareAudio::Silent
        },
    };
    member.request(start).await.unwrap();
    let user = member.user_id.get();
    let client = ScreenClient::open(member, Part::Sharer { user, sharing }).await;
    assert!(
        client.wait_until(MEDIA_WAIT, |stats| stats.connected).await,
        "sharer session not established"
    );
    client
}

/// Watches the share of `sharer` and opens its `screen` session.
pub async fn watch(member: &mut Member, sharer: UserId) -> ScreenClient {
    member
        .request(set_views(&[full_view(sharer)]))
        .await
        .unwrap();
    ScreenClient::open(member, Part::Viewer).await
}

/// `sdp_offer` of the `screen` session, with the role of its lines.
pub fn screen_offer(sdp: String, tracks: Vec<OfferedTrack>) -> ClientMessage {
    let tracks = OfferedTracks::new(tracks).unwrap();
    ClientMessage::SdpOffer {
        session: OfferSession::Screen { tracks },
        sdp: SessionDescription::new(sdp).unwrap(),
    }
}

/// Nothing from the `screen` session (offer or answer) arrives within 500 ms.
pub async fn assert_no_screen_signaling(member: &mut Member) {
    let renegotiation = tokio::time::timeout(
        Duration::from_millis(500),
        member.expect(|message| {
            matches!(
                message,
                ServerMessage::SdpOffer {
                    session: MediaSession::Screen,
                    ..
                } | ServerMessage::SdpAnswer {
                    session: MediaSession::Screen,
                    ..
                }
            )
        }),
    )
    .await;
    assert!(renegotiation.is_err(), "{renegotiation:?}");
}

/// Versions wanted from `member`, a sharer, at the next change.
pub async fn next_versions(member: &mut Member) -> Vec<VideoVersion> {
    let wanted = |message: &ServerMessage| {
        matches!(
            message,
            ServerMessage::Video(VideoEvent::VideoVersionsWanted { .. })
        )
    };
    match member.expect(wanted).await {
        ServerMessage::Video(VideoEvent::VideoVersionsWanted { versions, .. }) => {
            versions.as_slice().to_vec()
        }
        _ => unreachable!(),
    }
}

/// What a sharer sends.
#[derive(Debug, Clone, Copy)]
pub struct Sharing {
    /// Bitrate of the ordinary frames of the full version at 30 per second
    /// (a key frame weighs three times more).
    pub kbps: u32,
    /// Also sends the share sound.
    pub audio: bool,
    /// Also sends the light version, four times lighter.
    pub light: bool,
    /// Pictures per second.
    pub fps: u32,
}

/// Role of the client in the `screen` session.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// Sends fake frames and its sound. Key frame at the start and on server
    /// request only.
    Sharer {
        /// Identifier of the sharer, written into each frame.
        user: u64,
        /// What they send.
        sharing: Sharing,
    },
    /// Offers a video track and an audio track for reception (first slot).
    Viewer,
    /// The same for the three slots of the shares.
    WideViewer,
    /// Offers all that a session can carry (27 lines), and sends nothing.
    Everything,
}

impl Part {
    /// Tracks it offers.
    fn media(self) -> Vec<(MediaKind, Direction)> {
        use Direction::{RecvOnly, SendOnly};
        use MediaKind::{Audio, Video};
        match self {
            Self::Sharer { sharing, .. } => {
                let mut media = vec![(Video, SendOnly)];
                media.extend(sharing.light.then_some((Video, SendOnly)));
                media.extend(sharing.audio.then_some((Audio, SendOnly)));
                media
            }
            Self::Viewer => vec![(Video, RecvOnly), (Audio, RecvOnly)],
            Self::WideViewer => [(Video, RecvOnly), (Audio, RecvOnly)].repeat(3),
            Self::Everything => [
                vec![(Video, SendOnly); 4],
                vec![(Audio, SendOnly)],
                vec![(Video, RecvOnly); 19],
                vec![(Audio, RecvOnly); 3],
            ]
            .concat(),
        }
    }
}

/// What the network does to the pictures on their way to the client. Those
/// it loses are lost for good: so are the ones sent again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Network {
    /// Loses nothing.
    #[default]
    Sound,
    /// Loses one packet out of this many.
    Lossy(u32),
    /// Loses all those that arrive this soon after the first one.
    LosesStart(Duration),
}

/// Client of the `screen` session.
pub struct ScreenClient {
    answers: mpsc::Sender<String>,
    offers: mpsc::Sender<Renegotiation>,
    network: watch::Sender<Network>,
    /// Counts of the client, kept by its task.
    pub stats: Arc<Mutex<Stats>>,
    task: JoinHandle<()>,
}

impl ScreenClient {
    /// Prepares the session on the interface through which `member` reaches the
    /// server; returns the offer `sdp_offer` to send.
    pub async fn start(member: &Member, part: Part) -> (Self, ClientMessage) {
        let local_ip = member.connection.local_addr().unwrap().ip();
        let (session, (sdp, tracks)) = Session::new(local_ip, part).await;
        let stats = Arc::clone(&session.stats);
        let (answers, inbox) = mpsc::channel(4);
        let (offers, renegotiations) = mpsc::channel(1);
        let (network, weather) = watch::channel(Network::default());
        let task = tokio::spawn(session.run(inbox, renegotiations, weather));
        let offer = screen_offer(sdp, tracks);
        (
            Self {
                answers,
                offers,
                network,
                stats,
                task,
            },
            offer,
        )
    }

    /// Opens the session: sends the offer and passes the server answer.
    pub async fn open(member: &mut Member, part: Part) -> Self {
        let (client, offer) = Self::start(member, part).await;
        client.negotiate(member, offer).await;
        client
    }

    /// Renegotiates the open session by adding these tracks (a sharer
    /// who starts watching, for example).
    pub async fn renegotiate(&self, member: &mut Member, media: &[(MediaKind, Direction)]) {
        self.replace_tracks(member, Vec::new(), media).await;
    }

    /// Renegotiates the open session by stopping the lines of these roles and
    /// adding these tracks.
    pub async fn replace_tracks(
        &self,
        member: &mut Member,
        stopped: Vec<TrackRole>,
        media: &[(MediaKind, Direction)],
    ) {
        let (reply, offer) = oneshot::channel();
        let request = Renegotiation {
            stopped,
            media: media.to_vec(),
            reply,
        };
        self.offers.send(request).await.unwrap();
        let (sdp, tracks) = offer.await.unwrap();
        self.negotiate(member, screen_offer(sdp, tracks)).await;
    }

    /// Sends an offer and passes the server answer to the session.
    pub async fn negotiate(&self, member: &mut Member, offer: ClientMessage) {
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
            panic!("\"screen\" offer refused: {answer:?}");
        };
        self.answers.send(sdp.into_inner()).await.unwrap();
    }

    /// From now on, the pictures reach the client through this network.
    pub fn suffer(&self, network: Network) {
        self.network.send_replace(network);
    }

    /// Copy of the counts.
    pub fn snapshot(&self) -> Stats {
        self.stats.lock().unwrap().clone()
    }

    /// Waits until `done` is true; `false` after `timeout`.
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

    /// Closes the session and stops the client; returns its counts.
    pub async fn stop(self) -> Stats {
        drop(self.answers);
        self.task.await.unwrap();
        self.stats.lock().unwrap().clone()
    }
}
