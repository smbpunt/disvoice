//! Tools for the screen relay tests: WebRTC client of the `screen`
//! session (str0m, H.264 108 profile `42e01f` with its RTX 109, and Opus),
//! synthetic sharer and viewer. The client runs in its own
//! task (`session`); its counts are read by the test.

#![allow(dead_code)]

mod session;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, OfferSession, OfferedTrack, OfferedTracks,
    ServerMessage, SessionDescription, ShareAudio, ShareSource, UserId,
};
use str0m::media::{Direction, MediaKind};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::voice_common::{Member, VoiceServer, full_view, set_views};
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

/// Announces a share and opens its `screen` session, established on return.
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

/// Frames received from `sharer`.
pub fn frames_from(stats: &Stats, sharer: UserId) -> usize {
    stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == sharer.get())
        .count()
}

/// After each gap in the received frame numbers, the flow resumes
/// with a key frame; returns the number of gaps.
pub fn assert_resumes_on_keyframes(frames: &[Received]) -> usize {
    let mut gaps = 0;
    for pair in frames.windows(2) {
        if pair[1].sequence != pair[0].sequence + 1 {
            gaps += 1;
            assert!(pair[1].keyframe, "resume without key frame: {pair:?}");
        }
    }
    gaps
}

/// Header mark of the fake frames.
const VIDEO_MAGIC: &[u8; 4] = b"DVV|";

/// Size of a share sound frame (stereo Opus, 128 kbit/s, 20 ms).
const AUDIO_BYTES: usize = 320;

/// Fake H.264 frame (Annex B): SPS, PPS and IDR slice for a key
/// frame, ordinary slice otherwise. The header (sharer, number) is written
/// in ASCII hexadecimal to never imitate a start code (00 00 01).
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

/// Sharer and number of a received fake frame, and whether it is a key frame.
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

/// Frame received by a viewer.
#[derive(Debug, Clone, Copy)]
pub struct Received {
    /// Sharer who sent it.
    pub sharer: u64,
    /// Number of the frame at the sharer (consecutive at sending).
    pub sequence: u64,
    /// Key frame.
    pub keyframe: bool,
    /// Size, in bytes.
    pub bytes: usize,
    /// Instant of reception.
    pub at: Instant,
}

/// Counts of a client.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    /// Session established (ICE and DTLS).
    pub connected: bool,
    /// Session closed (end received from the server or ICE lost).
    pub closed: bool,
    /// Frames received (viewer).
    pub frames: Vec<Received>,
    /// Sharer of each sound frame received (viewer).
    pub audio: Vec<u64>,
    /// Frames sent: instant and size (sharer).
    pub sent: Vec<(Instant, usize)>,
    /// Key frame requests received from the server (sharer).
    pub keyframe_requests: u64,
    /// Key frames sent (sharer).
    pub keyframes_sent: u64,
}

impl Stats {
    /// Bytes received between these instants.
    pub fn received_between(&self, from: Instant, to: Instant) -> usize {
        self.frames
            .iter()
            .filter(|frame| frame.at >= from && frame.at < to)
            .map(|frame| frame.bytes)
            .sum()
    }

    /// Bytes sent between these instants.
    pub fn sent_between(&self, from: Instant, to: Instant) -> usize {
        self.sent
            .iter()
            .filter(|(at, _)| *at >= from && *at < to)
            .map(|(_, bytes)| *bytes)
            .sum()
    }
}

/// Role of the client in the `screen` session.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// Sends fake frames at `kbps`, 30 per second, and its sound if
    /// `audio`. Key frame at the start and on server request only.
    Sharer {
        /// Identifier of the sharer, written into each frame.
        user: u64,
        /// Bitrate of ordinary frames (a key frame weighs three times more).
        kbps: u32,
        /// Also sends the share sound.
        audio: bool,
    },
    /// Offers a video track and an audio track for reception.
    Viewer,
}

/// Client of the `screen` session.
pub struct ScreenClient {
    answers: mpsc::Sender<String>,
    offers: mpsc::Sender<Renegotiation>,
    /// Counts of the client, kept by its task.
    pub stats: Arc<Mutex<Stats>>,
    task: JoinHandle<()>,
}

impl ScreenClient {
    /// Prepares the session on the interface through which `member` reaches the
    /// server; returns the offer `sdp_offer` to send.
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
        let (session, (sdp, tracks)) = Session::new(local_ip, media, part).await;
        let stats = Arc::clone(&session.stats);
        let (answers, inbox) = mpsc::channel(4);
        let (offers, renegotiations) = mpsc::channel(1);
        let task = tokio::spawn(session.run(inbox, renegotiations));
        let offer = screen_offer(sdp, tracks);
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

    /// Opens the session: sends the offer and passes the server answer.
    pub async fn open(member: &mut Member, part: Part) -> Self {
        let (client, offer) = Self::start(member, part).await;
        client.negotiate(member, offer).await;
        client
    }

    /// Renegotiates the open session by adding these tracks (a sharer
    /// who starts watching, for example).
    pub async fn renegotiate(&self, member: &mut Member, media: &[(MediaKind, Direction)]) {
        let (reply, offer) = oneshot::channel();
        let request = Renegotiation {
            media: media.to_vec(),
            reply,
        };
        self.offers.send(request).await.unwrap();
        let (sdp, tracks) = offer.await.unwrap();
        self.negotiate(member, screen_offer(sdp, tracks)).await;
    }

    /// Sends an offer and passes the server answer to the session.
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
            panic!("\"screen\" offer refused: {answer:?}");
        };
        self.answers.send(sdp.into_inner()).await.unwrap();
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

    /// Stops the client; returns its counts.
    pub async fn stop(self) -> Stats {
        drop(self.answers);
        self.task.await.unwrap();
        self.stats.lock().unwrap().clone()
    }
}
