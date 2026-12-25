//! A video under limits, watched, and what its viewers may receive (F474).

use std::time::{Duration, Instant};

use disvoice_protocol::{
    FrameRate, ShareDefinition, VideoBitrate, VideoDefinition, VideoKind, VideoLimits, VideoView,
    ViewAudio, ViewVersion,
};

use super::frames::{AUDIO_BYTES, Received, Stats};
use super::sharing::{Part, Sharing};
use super::{MEDIA_WAIT, ScreenClient, seated, share_as};
use crate::common::Client;
use crate::voice_common::{
    Member, VoiceServer, full_view, set_limits, set_views, start_with_admin, webcam_view,
};

/// Share or webcam of alice on a server of its own.
pub struct Scene {
    pub server: VoiceServer,
    /// Outside voice, sets the limits.
    pub admin: Member,
    pub alice: Member,
    pub sharer: ScreenClient,
}

/// Limits of the shares; those of the webcams are the default ones.
pub fn limits(definition: VideoDefinition, frame_rate: FrameRate, kbps: u32) -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(definition).unwrap(),
        share_frame_rate: frame_rate,
        share_bitrate: VideoBitrate::from_kbps(kbps).unwrap(),
        ..VideoLimits::default()
    }
}

impl Scene {
    /// Starts a server whose admin sets `limits`, where alice sends this.
    pub async fn new(limits: VideoLimits, sharing: Sharing) -> Self {
        let client = Client::new();
        let server = start_with_admin(&client).await;
        let mut admin = Member::connect_as(&server, client, "chef").await;
        admin.request(set_limits(limits)).await.unwrap();
        let mut alice = seated(&server, "alice", server.lobby).await;
        let sharer = share_as(&mut alice, sharing).await;
        Self {
            server,
            admin,
            alice,
            sharer,
        }
    }

    /// The admin sets `limits` while the video goes on.
    pub async fn hold(&mut self, limits: VideoLimits) {
        self.admin.request(set_limits(limits)).await.unwrap();
    }

    /// View of the share, in this version.
    pub fn view(&self, version: ViewVersion, audio: ViewAudio) -> VideoView {
        VideoView {
            version,
            audio,
            ..full_view(self.alice.user_id)
        }
    }

    /// View of the webcam, in this version.
    pub fn webcam(&self, version: ViewVersion) -> VideoView {
        VideoView {
            version,
            ..webcam_view(self.alice.user_id)
        }
    }

    /// A new member who watches this.
    pub async fn viewer(&self, nickname: &str, view: VideoView) -> (Member, ScreenClient) {
        let mut member = seated(&self.server, nickname, self.server.lobby).await;
        member.request(set_views(&[view])).await.unwrap();
        let part = match view.kind {
            VideoKind::Share => Part::Viewer,
            VideoKind::Webcam => Part::WebcamViewer,
        };
        let client = ScreenClient::open(&mut member, part).await;
        (member, client)
    }
}

/// Waits until this viewer has received `count` more frames.
pub async fn receives(viewer: &ScreenClient, count: usize) {
    let before = viewer.snapshot().frames.len();
    let enough = |stats: &Stats| stats.frames.len() >= before + count;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await, "no picture");
}

/// This viewer, once what was on its way has arrived, receives no picture for
/// one second.
pub async fn receives_nothing(viewer: &ScreenClient) {
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = viewer.snapshot().frames.len();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(viewer.snapshot().frames.len(), before);
}

/// No frame received announces more than this size, nor an unreadable one.
pub fn assert_fit(frames: &[Received], (width, height): (u32, u32)) {
    for frame in frames {
        assert!(!frame.units.unreadable, "{frame:?}");
        let fits = |size: (u32, u32)| size.0 <= width && size.1 <= height;
        assert!(frame.units.size.is_none_or(fits), "{frame:?}");
    }
}

/// Bytes received at each instant, sound included.
pub fn bytes(stats: &Stats) -> Vec<(Instant, usize)> {
    let frames = stats.frames.iter().map(|frame| (frame.at, frame.bytes));
    let sounds = stats.audio.iter().map(|sound| (sound.at, AUDIO_BYTES));
    let mut received: Vec<_> = frames.chain(sounds).collect();
    received.sort_unstable();
    received
}

/// Pictures received at each instant, those hidden in a frame included.
pub fn pictures(frames: &[Received]) -> Vec<(Instant, usize)> {
    let count = |frame: &Received| (frame.at, usize::try_from(frame.units.pictures).unwrap());
    frames.iter().map(count).collect()
}

/// Between any two instants, n seconds apart, no more than n + 1 seconds of
/// this pace was received; one tenth of a second more is left to the way.
pub fn assert_held(received: &[(Instant, usize)], per_second: usize) {
    for (index, (from, _)) in received.iter().enumerate() {
        let mut total = 0;
        for (at, count) in &received[index..] {
            total += count;
            let seconds = (*at - *from).as_secs_f64() + 1.1;
            let most = per_second as f64 * seconds;
            assert!(total as f64 <= most, "{total} in {seconds} s");
        }
    }
}
