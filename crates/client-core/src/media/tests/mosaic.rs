//! Benches of a mosaic (V1.12), against a real server on the local loop, with
//! software codecs: memory over ten minutes of three shares and four webcams,
//! some of them closed and opened again, and delay of the image of a still
//! window, first watched then paused and taken back.
//!
//! Ignored by default (several minutes):
//!
//! ```text
//! cargo test --release -p disvoice-client-core \
//!     --lib media::tests::mosaic -- --ignored --nocapture --test-threads=1
//! ```
//!
//! The test process also contains the server, the patterns and the encoders of
//! the seven others: its memory is an upper bound of the viewer's alone.

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoKind, ViewAudio, ViewVersion};
use tokio::sync::mpsc;

use super::super::fake::NoShareAudio;
use super::memory::{display, resident_kib};
use super::replace::{Still, prepare};
use super::watching::{full, last};
use super::webcams::Webcam;
use super::{FULL_HD, FrameSize, Peer, TestCodecs, WAIT, server};
use crate::media::views::WantedVideo;
use crate::media::{LatestPicture, VideoFrame};

/// Warm-up: allocator, buffers of the encoders and decoders.
const WARM_UP: Duration = Duration::from_secs(30);

/// Length of the memory bench, warm-up included.
const LENGTH: Duration = Duration::from_secs(630);

/// Growth accepted over the second half of the bench. The resident memory first
/// rises for four to five minutes, even when no video is closed: the allocator
/// keeps freed pages, while the live allocations stay level. Half a megabyte
/// kept by each closed video would exceed this limit.
const MAX_SETTLED_GROWTH_KIB: u64 = 12 * 1024;

/// Time between two changes of the mosaic, and two samples of the memory.
const ROUND: Duration = Duration::from_secs(10);

/// Images measured of each kind.
const IMAGES: usize = 50;

/// Three shares and four webcams, by label of their image.
struct Room {
    shares: Vec<Peer>,
    webcams: Vec<Webcam>,
}

impl Room {
    async fn open(server: &disvoice_server::RunningServer) -> Self {
        let size = FrameSize::new(1280, 720).unwrap();
        let (mut shares, mut webcams) = (Vec::new(), Vec::new());
        for tag in 1..=3 {
            let mut peer = Peer::join(server, &format!("share{tag}")).await;
            peer.share_pattern(size, tag, Box::new(NoShareAudio)).await;
            shares.push(peer);
        }
        for tag in 4..=7 {
            webcams.push(Webcam::start(server, &format!("webcam{tag}"), tag).await);
        }
        Self { shares, webcams }
    }

    fn videos(&self) -> Vec<WantedVideo> {
        let shares = self.shares.iter();
        let shares = shares.map(|peer| full(peer.id(), VideoKind::Share));
        let webcams = self.webcams.iter();
        let webcams = webcams.map(|webcam| full(webcam.peer.id(), VideoKind::Webcam));
        shares.chain(webcams).collect()
    }

    /// The sender of the video `index` learns that it is wanted, or no longer.
    async fn follow(&mut self, index: usize) {
        match index.checked_sub(self.shares.len()) {
            None => self.shares[index].follow_wanted().await,
            Some(webcam) => self.webcams[webcam].follow_wanted().await,
        }
    }
}

/// A video on screen: its images, and the last one converted.
struct Screen {
    pictures: LatestPicture,
    shown: Option<Vec<u8>>,
    drawn: u64,
}

impl Screen {
    fn of(viewer: &Peer, video: &WantedVideo) -> Self {
        Self {
            pictures: viewer.pictures_of(video.video),
            shown: None,
            drawn: 0,
        }
    }

    /// Draws the new image, if there is one.
    fn draw(&mut self) {
        if self.pictures.has_changed().unwrap_or(false)
            && let Some(frame) = last(&mut self.pictures)
        {
            display(&frame, &mut self.shown);
            self.drawn += 1;
        }
    }
}

/// Draws every video at 60 images per second at most, until `end`; each of them
/// must have given images.
async fn draw_until(screens: &mut [Screen], end: Instant) {
    let before: Vec<_> = screens.iter().map(|screen| screen.drawn).collect();
    while Instant::now() < end {
        screens.iter_mut().for_each(Screen::draw);
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
    let mut drawn = screens.iter().zip(before);
    assert!(drawn.all(|(screen, before)| screen.drawn > before));
}

/// The video of this screen, no longer watched, is entirely freed: its decoder,
/// then its last image once nobody shows it any more.
async fn assert_freed(viewer: &Peer, open: usize, mut closed: Screen) {
    let decoders = async {
        while viewer.decoders.open_decoders() != open {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // The decoding thread is over: no newer image can come.
        while closed.pictures.changed().await.is_ok() {}
    };
    let freed = tokio::time::timeout(WAIT, decoders).await;
    freed.expect("the decoder of the closed video freed");
    let frame = last(&mut closed.pictures).expect("an image was shown");
    let image = Arc::downgrade(&frame);
    drop((frame, closed));
    assert_eq!(image.strong_count(), 0, "its last image is kept somewhere");
}

/// Seven videos on screen; at each round, one more is closed, checked to be
/// entirely freed, then opened again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "bench of ten minutes, run by hand"]
async fn the_viewer_memory_stays_stable_over_a_mosaic() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut room = Room::open(&server).await;
    let mut viewer = Peer::join(&server, "viewer").await;
    let (audio, _heard) = mpsc::channel(1);
    let videos = room.videos();
    viewer.show(&videos, &audio).await;
    for index in 0..videos.len() {
        room.follow(index).await;
    }
    let mut screens: Vec<_> = videos.iter().map(|one| Screen::of(&viewer, one)).collect();
    let started = Instant::now();
    draw_until(&mut screens, started + WARM_UP).await;

    let mut samples = vec![resident_kib()];
    for round in 0.. {
        if started.elapsed() >= LENGTH {
            break;
        }
        let index = round % videos.len();
        let closed = screens.remove(index);
        let mut others = videos.clone();
        others.remove(index);
        viewer.show(&others, &audio).await;
        room.follow(index).await;
        assert_freed(&viewer, others.len(), closed).await;
        viewer.show(&videos, &audio).await;
        room.follow(index).await;
        screens.insert(index, Screen::of(&viewer, &videos[index]));
        draw_until(&mut screens, Instant::now() + ROUND).await;
        samples.push(resident_kib());
    }
    let rounds = samples.len() - 1;
    let (first, settled) = (samples[0], samples[samples.len() / 2]);
    let end = samples[rounds];
    let seconds = started.elapsed().as_secs();
    println!("V112_MEMORY {seconds} s, {rounds} videos closed, samples (KiB)={samples:?}");
    println!("V112_MEMORY start={first} KiB half-way={settled} KiB end={end} KiB");
    assert!(
        rounds >= 2 * videos.len(),
        "every video closed in each half"
    );
    assert!(
        end <= settled + MAX_SETTLED_GROWTH_KIB,
        "memory still rising: {settled} KiB half-way, then {end} KiB"
    );
}

/// Median, 95th percentile and worst of these delays, the last one under a
/// second.
fn assert_quick(what: &str, mut delays: Vec<Duration>) {
    delays.sort_unstable();
    let count = delays.len();
    let (p50, p95) = (delays[count / 2], delays[count * 95 / 100]);
    let max = delays[count - 1];
    println!("V112_{what} count={count} p50={p50:?} p95={p95:?} max={max:?}");
    assert!(max < Duration::from_secs(1), "{what}: {delays:?}");
}

/// Delay between the request that `viewer` receives this share in full and the
/// next image, `sharer` sending nothing of it before.
async fn image_after(viewer: &mut Peer, sharer: &mut Peer, codecs: &TestCodecs) -> Duration {
    let encoded = codecs.encoded();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(codecs.encoded(), encoded, "nothing before the request");
    let share = full(sharer.id(), VideoKind::Share);
    let kept = match viewer.share.videos().is_empty() {
        true => None,
        false => last(&mut viewer.pictures()),
    };
    let (audio, _) = mpsc::channel(1);
    let asked = Instant::now();
    viewer.show(&[share], &audio).await;
    sharer.follow_wanted().await;
    let mut pictures = viewer.pictures_of(share.video);
    let is_new = |frame: Option<Arc<VideoFrame>>| match (&frame, &kept) {
        (Some(frame), Some(kept)) => !Arc::ptr_eq(frame, kept),
        (frame, _) => frame.is_some(),
    };
    let new = async {
        while !is_new(last(&mut pictures)) {
            pictures.changed().await.unwrap();
        }
    };
    tokio::time::timeout(WAIT, new).await.expect("an image");
    asked.elapsed()
}

/// A still 1080p window: from the request to watch it to its first decoded
/// image, then from the end of a pause (what a fullscreen covers) to the next.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "bench of a few minutes, run by hand on a quiet machine"]
async fn a_still_window_shows_in_less_than_a_second() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    let window = Box::new(Still::new(FULL_HD, 4));
    let codecs = Arc::new(TestCodecs::default());
    let prepared = prepare(window, Box::new(NoShareAudio), &codecs).await;
    let (_, offer) = alice.share(prepared).await;
    alice.negotiate(offer).await;

    let paused = WantedVideo {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full(alice.id(), VideoKind::Share)
    };
    let (mut first, mut resumed) = (Vec::new(), Vec::new());
    for _ in 0..IMAGES {
        first.push(image_after(&mut bob, &mut alice, &codecs).await);
        let (audio, _) = mpsc::channel(1);
        bob.show(&[paused], &audio).await;
        alice.follow_wanted().await;
        resumed.push(image_after(&mut bob, &mut alice, &codecs).await);
        bob.watch_nothing().await;
        alice.follow_wanted().await;
    }
    println!("V112_FIRST_IMAGE of all, session opened: {:?}", first[0]);
    assert_quick("FIRST_IMAGE", first);
    assert_quick("AFTER_A_PAUSE", resumed);
}
