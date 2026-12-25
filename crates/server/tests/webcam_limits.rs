//! The server does not believe who sends a webcam, end to end on a real
//! server (F474): size, pace and bitrate of each version, limits lowered
//! meanwhile, and an honest client who loses nothing. The right and the
//! number: `webcam_signaling.rs`; the shares: `screen_limits.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    LIGHT_FRAME_RATE, LIGHT_WEBCAM_MAX_KBPS, LIGHT_WEBCAM_SIZE, VideoDefinition, VideoLimits,
    VideoView, ViewMark, ViewVersion, WebcamBitrate, WebcamDefinition,
};
use screen_common::frames::{Received, Stats, assert_resumes_on_keyframes};
use screen_common::scene::{
    Scene, assert_fit, assert_held, bytes, pictures, receives, receives_nothing,
};
use screen_common::sharing::{Shape, Sharing, Track};
use voice_common::{Member, set_views};

const P720: (u32, u32) = (1280, 720);
const P1080: (u32, u32) = (1920, 1080);

/// Bitrate sent, below the caps of the tests that are not about it.
const KBPS: u32 = 1000;

/// Pictures per second relayed at most, full then light: 10% of margin.
const PACE: usize = 33;
const PACE_LIGHT: usize = 17;

/// Delay left to the client, and what a picture takes to arrive.
const GRACE: Duration = Duration::from_secs(2);
const MARGIN: Duration = Duration::from_millis(150);

/// Limits of the webcams; those of the shares are the default ones, wider.
fn limits(definition: VideoDefinition, kbps: u64) -> VideoLimits {
    VideoLimits {
        webcam_definition: WebcamDefinition::new(definition).unwrap(),
        webcam_bitrate: WebcamBitrate::new(kbps).unwrap(),
        ..VideoLimits::default()
    }
}

/// Full version alone.
fn full(size: (u32, u32), fps: u32) -> Sharing {
    Sharing {
        full: Track::new(size, fps, KBPS),
        ..Sharing::webcam(fps, KBPS)
    }
}

/// Both versions, the light one at this size and pace.
fn with_light(size: (u32, u32), fps: u32) -> Sharing {
    Sharing {
        light: Some(Track::new(size, fps, 250)),
        ..full(P720, 30)
    }
}

/// Numbers follow one another.
fn assert_unbroken(frames: &[Received]) {
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// F474, size: a webcam in 1080p under a limit of 720p never reaches the
/// viewer, who receives the first key frame that complies.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_webcam_larger_than_the_limit_is_not_relayed() {
    let scene = Scene::new(limits(VideoDefinition::P720, 3000), full(P1080, 30)).await;
    let view = scene.webcam(ViewVersion::Full);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives_nothing(&viewer).await;
    assert!(viewer.snapshot().frames.is_empty());
    let sent = scene.sharer.snapshot();
    assert!(sent.keyframes_sent >= 2, "it was not even tried");

    scene.sharer.send(full(P720, 30)).await;
    receives(&viewer, 20).await;
    scene.sharer.send(full(P1080, 30)).await;
    receives_nothing(&viewer).await;
    let stats = viewer.stop().await;
    assert_eq!(stats.frames[0].units.size, Some(P720));
    assert!(stats.frames[0].keyframe);
    assert_fit(&stats.frames, P720);
    assert_unbroken(&stats.frames);
    scene.sharer.stop().await;
}

/// F474, size: the light version of a webcam is smaller than that of a share;
/// a picture that would fit in the latter is not relayed, and does not disturb
/// the full version.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_large_picture_on_the_light_track_is_not_relayed() {
    let large = with_light(disvoice_protocol::LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE);
    let scene = Scene::new(limits(VideoDefinition::P1080, 3000), large).await;
    let (_bob, viewer) = scene.viewer("bob", scene.webcam(ViewVersion::Light)).await;
    let (_carol, other) = scene
        .viewer("carole", scene.webcam(ViewVersion::Full))
        .await;
    receives(&other, 20).await;
    receives_nothing(&viewer).await;
    assert!(viewer.snapshot().frames.is_empty());
    assert!(scene.sharer.snapshot().light_requests >= 2);

    let fitting = with_light(LIGHT_WEBCAM_SIZE, LIGHT_FRAME_RATE);
    scene.sharer.send(fitting).await;
    receives(&viewer, 20).await;
    let stats = viewer.stop().await;
    assert_fit(&stats.frames, LIGHT_WEBCAM_SIZE);
    assert_eq!(stats.frames[0].units.size, Some(LIGHT_WEBCAM_SIZE));
    assert_unbroken(&other.stop().await.frames);
    scene.sharer.stop().await;
}

/// What bob receives in 5 seconds of `version`.
async fn hurried(sending: Sharing, version: ViewVersion) -> Vec<Received> {
    let scene = Scene::new(limits(VideoDefinition::P1080, 3000), sending).await;
    let (_bob, viewer) = scene.viewer("bob", scene.webcam(version)).await;
    receives(&viewer, 1).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let stats = viewer.stop().await;
    scene.sharer.stop().await;
    stats.frames
}

/// F474, pace: 60 pictures per second, which the limit of the shares allows,
/// two pictures hidden in each frame, or 30 in the light version, are held at
/// the pace of a webcam and its margin; the viewer starts again from a key
/// frame.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pace_is_held() {
    let hidden = Sharing {
        full: Track {
            shape: Shape::Doubled,
            ..full(P1080, 30).full
        },
        ..full(P1080, 30)
    };
    let received = tokio::join!(
        hurried(full(P1080, 60), ViewVersion::Full),
        hurried(hidden, ViewVersion::Full),
        hurried(with_light(LIGHT_WEBCAM_SIZE, 30), ViewVersion::Light),
    );
    for (frames, pace) in [
        (received.0, PACE),
        (received.1, PACE),
        (received.2, PACE_LIGHT),
    ] {
        let pictures = pictures(&frames);
        assert_held(&pictures, pace);
        let total: usize = pictures.iter().map(|(_, count)| count).sum();
        assert!(total >= 2 * pace, "the relay keeps going: {total}");
        assert!(assert_resumes_on_keyframes(&frames) >= 1);
    }
}

/// What this viewer received since `from` stays under `kbps`, and shows that
/// frames beyond it were refused.
fn assert_capped(stats: &Stats, from: Instant, kbps: u32) {
    let per_second = usize::try_from(kbps * 125).unwrap();
    let mut received = bytes(stats);
    received.retain(|(at, _)| *at >= from);
    assert_held(&received, per_second);
    let total: usize = received.iter().map(|(_, bytes)| bytes).sum();
    assert!(total >= 2 * per_second, "the relay keeps going: {total}");
    assert!(assert_resumes_on_keyframes(&stats.frames) >= 1);
}

/// F474, bitrate: twice the cap is held at the cap, in each version, that of
/// the light one being fixed; lowered, the cap of the full one applies at
/// once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bitrate_of_each_version_is_held() {
    let light = Track::new(
        LIGHT_WEBCAM_SIZE,
        LIGHT_FRAME_RATE,
        LIGHT_WEBCAM_MAX_KBPS * 2,
    );
    let sending = Sharing {
        light: Some(light),
        ..Sharing::webcam(30, 4000)
    };
    let scene = Scene::new(limits(VideoDefinition::P1080, 2000), sending).await;
    let start = Instant::now();
    let (_bob, first) = scene.viewer("bob", scene.webcam(ViewVersion::Full)).await;
    let (_carol, second) = scene
        .viewer("carole", scene.webcam(ViewVersion::Light))
        .await;
    receives(&first, 1).await;
    receives(&second, 1).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_capped(&first.snapshot(), start, 2000);

    let lower = limits(VideoDefinition::P1080, 1000);
    scene.server.server.hold_videos(lower).await;
    let lowered = Instant::now() + MARGIN;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_capped(&first.stop().await, lowered, 1000);
    assert_capped(&second.stop().await, start, LIGHT_WEBCAM_MAX_KBPS);
    scene.sharer.stop().await;
}

/// F474, limit lowered: a webcam that changes nothing goes on for 2 seconds at
/// most; one that sets itself within the delay goes on without a cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lowered_limit_holds_after_two_seconds() {
    let scene = Scene::new(limits(VideoDefinition::P1080, 3000), full(P1080, 30)).await;
    let view = scene.webcam(ViewVersion::Full);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 20).await;
    let smaller = limits(VideoDefinition::P720, 3000);
    scene.server.server.hold_videos(smaller).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    scene.sharer.send(full(P720, 30)).await;
    tokio::time::sleep(GRACE).await;
    receives(&viewer, 20).await;
    assert_unbroken(&viewer.snapshot().frames);

    let smaller = limits(VideoDefinition::P480, 3000);
    let lowered = Instant::now();
    scene.server.server.hold_videos(smaller).await;
    tokio::time::sleep(GRACE + Duration::from_secs(2)).await;
    let stats = viewer.stop().await;
    let last = stats.frames.last().unwrap().at;
    assert!(last > lowered + Duration::from_millis(1500), "delay left");
    assert!(last < lowered + GRACE + MARGIN, "too large for too long");
    scene.sharer.stop().await;
}

/// Has a key frame asked for every 500 ms, by new marks.
async fn restless(member: &mut Member, view: VideoView, until: Instant) {
    let mut ticks = tokio::time::interval(Duration::from_millis(500));
    let mut mark = 0u8;
    while Instant::now() < until {
        ticks.tick().await;
        mark = mark.wrapping_add(1);
        let view = VideoView {
            mark: ViewMark(mark),
            ..view
        };
        member.request(set_views(&[view])).await.unwrap();
    }
}

/// F474, witness: a webcam within the limits, for one minute, with a key frame
/// asked for every 500 ms that it adds to its pace: every picture sent is
/// relayed, in both versions.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_honest_webcam_loses_no_picture() {
    let sending = Sharing {
        extra_keyframes: true,
        ..with_light(LIGHT_WEBCAM_SIZE, LIGHT_FRAME_RATE)
    };
    let scene = Scene::new(limits(VideoDefinition::P720, 1500), sending).await;
    let full = scene.webcam(ViewVersion::Full);
    let light = scene.webcam(ViewVersion::Light);
    let (_bob, first) = scene.viewer("bob", full).await;
    let (_carol, second) = scene.viewer("carole", light).await;
    let (mut dave, third) = scene.viewer("dave", full).await;
    let (mut erin, fourth) = scene.viewer("erin", light).await;
    for viewer in [&first, &second] {
        receives(viewer, 1).await;
    }
    let until = Instant::now() + Duration::from_secs(60);
    tokio::join!(
        restless(&mut dave, full, until),
        restless(&mut erin, light, until),
    );
    let sent = scene.sharer.snapshot();
    assert!(sent.keyframe_requests >= 100, "{}", sent.keyframe_requests);
    assert!(sent.light_requests >= 100, "{}", sent.light_requests);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (first, second) = (first.stop().await, second.stop().await);
    for (stats, fps) in [(&first, 30), (&second, LIGHT_FRAME_RATE)] {
        assert_unbroken(&stats.frames);
        assert!(stats.frames.len() >= usize::try_from(fps * 60).unwrap() + 90);
    }
    let last = first.frames.last().unwrap().sequence;
    assert!(last + 1 >= sent.sent.len() as u64, "the end is missing");
    for viewer in [third, fourth] {
        viewer.stop().await;
    }
    scene.sharer.stop().await;
}
