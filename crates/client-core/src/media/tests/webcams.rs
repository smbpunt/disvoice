//! Three shares and four webcams at once (F461), against a real server. The
//! webcams come from a bare session, without a camera: `filming` has the one of
//! the application.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use disvoice_protocol::{ClientMessage, VideoKind, VideoRequest, VideoVersion, WantedVersions};
use disvoice_server::RunningServer;
use tokio::sync::mpsc;

use super::super::fake::{NoShareAudio, OpenH264Encoder, pattern};
use super::watching::{full, last, pictures_while};
use super::{Peer, server, small};
use crate::media::{FrameKind, VideoEncoder};
use crate::voice::screen_transport::{MediaOutlet, SenderSignals, TrackGroup};

/// Pace of the test webcams: enough to follow them.
const PACE: Duration = Duration::from_millis(66);

/// Someone whose webcam films the pattern labelled `tag`.
pub(super) struct Webcam {
    pub(super) peer: Peer,
    signals: Arc<SenderSignals>,
    stop: Arc<AtomicBool>,
    film: Option<JoinHandle<()>>,
}

impl Webcam {
    pub(super) async fn start(server: &RunningServer, name: &str, tag: u8) -> Self {
        let mut peer = Peer::join(server, name).await;
        let started = ClientMessage::Video(VideoRequest::StartWebcam);
        peer.request(started).await;
        let none = WantedVersions::default();
        let signals = SenderSignals::new(VideoKind::Webcam, &none, Arc::default());
        let signals = Arc::new(signals);
        let session = peer.share.session();
        session
            .set_sender(VideoKind::Webcam, Some(Arc::clone(&signals)))
            .await
            .unwrap();
        let outlet = session.media_outlet(Arc::clone(&signals));
        let sent = vec![TrackGroup::Sent(VideoKind::Webcam)];
        let offer = crate::media::offer_tracks(session, sent).await.unwrap();
        peer.negotiate(offer).await;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let film = std::thread::spawn(move || film(&outlet, tag, &stopped));
        Self {
            peer,
            signals,
            stop,
            film: Some(film),
        }
    }

    /// The server tells which versions to send.
    pub(super) async fn follow_wanted(&mut self) {
        self.peer.follow_wanted().await;
        self.signals.want(&self.peer.wanted);
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(film) = self.film.take() {
            let _ = film.join();
        }
    }
}

fn film(outlet: &MediaOutlet, tag: u8, stopped: &AtomicBool) {
    let mut encoder = OpenH264Encoder::default();
    let signals = outlet.signals().version(VideoVersion::Full);
    let mut index = 0;
    while !stopped.load(Ordering::Relaxed) {
        std::thread::sleep(PACE);
        if !signals.is_open() {
            continue;
        }
        let kind = match signals.take_keyframe() {
            true => FrameKind::Key,
            false => FrameKind::Delta,
        };
        let frame = pattern(small(), tag, index).with_timestamp(PACE * index);
        index += 1;
        if let Some(encoded) = encoder.encode(&frame, kind).unwrap() {
            outlet.picture(VideoVersion::Full, encoded);
        }
    }
}

/// F461: seven videos of seven people at once, each under its own name; those
/// taken away free their decoder, the others go on.
#[tokio::test(flavor = "multi_thread")]
async fn three_shares_and_four_webcams_arrive_together() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut viewer = Peer::join(&server, "viewer").await;
    let (audio, _heard) = mpsc::channel(1);
    let (mut sharers, mut webcams, mut videos) = (Vec::new(), Vec::new(), Vec::new());
    for tag in 1..=3 {
        let mut peer = Peer::join(&server, &format!("share{tag}")).await;
        peer.share_pattern(small(), tag, Box::new(NoShareAudio))
            .await;
        videos.push((full(peer.id(), VideoKind::Share), tag));
        sharers.push(peer);
    }
    for tag in 4..=7 {
        let webcam = Webcam::start(&server, &format!("webcam{tag}"), tag).await;
        videos.push((full(webcam.peer.id(), VideoKind::Webcam), tag));
        webcams.push(webcam);
    }
    let all: Vec<_> = videos.iter().map(|(video, _)| *video).collect();
    viewer.show(&all, &audio).await;
    for sharer in &mut sharers {
        sharer.follow_wanted().await;
    }
    for webcam in &mut webcams {
        webcam.follow_wanted().await;
    }
    assert_eq!(viewer.share.videos().len(), 7);
    assert_eq!(viewer.decoders.open_decoders(), 7);
    see_each(&viewer, &videos).await;

    // One share and two webcams taken away.
    let kept = [&videos[1..4], &videos[6..]].concat();
    let left: Vec<_> = kept.iter().map(|(video, _)| *video).collect();
    viewer.show(&left, &audio).await;
    let freed = async {
        while viewer.decoders.open_decoders() != 4 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(super::WAIT, freed)
        .await
        .expect("three decoders freed");
    see_each(&viewer, &kept).await;
}

/// Three new images of each video, all of them its own.
async fn see_each(viewer: &Peer, videos: &[(crate::media::views::WantedVideo, u8)]) {
    for (wanted, tag) in videos {
        let mut pictures = viewer.pictures_of(wanted.video);
        last(&mut pictures);
        let seen = pictures_while(pictures, |seen| seen.len() < 3).await;
        let own = seen
            .iter()
            .all(|frame| frame.tag == *tag && frame.psnr > 30.0);
        assert!(own, "{wanted:?}: {seen:?}");
    }
}
