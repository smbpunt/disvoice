//! The server does not believe the sharer, end to end on a real server
//! (F474): size, pace and bitrate of each version, limits lowered during a
//! share, and an honest client who loses nothing. SPSs that lie or cannot be
//! read: `screen_hostile.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    FrameRate, LIGHT_FRAME_RATE, LIGHT_SHARE_MAX_KBPS, LIGHT_SHARE_SIZE, VideoDefinition,
    VideoView, ViewAudio, ViewMark, ViewVersion,
};
use screen_common::KBPS;
use screen_common::frames::{Received, assert_resumes_on_keyframes};
use screen_common::scene::{
    Scene, assert_fit, assert_held, bytes, limits, pictures, receives, receives_nothing,
};
use screen_common::sharing::{Shape, Sharing, Track};
use voice_common::{Member, set_views};

const P720: (u32, u32) = (1280, 720);
const P1080: (u32, u32) = (1920, 1080);

/// Pictures per second relayed at most for a limit of 30, then for the light
/// version: 10% of margin.
const PACE_30: usize = 33;
const PACE_LIGHT: usize = 17;

/// Delay left to the client, and what a picture takes to arrive.
const GRACE: Duration = Duration::from_secs(2);
const MARGIN: Duration = Duration::from_millis(150);

/// Full version alone.
fn full(size: (u32, u32), fps: u32) -> Sharing {
    Sharing {
        full: Track::new(size, fps, KBPS),
        ..Sharing::full(fps, KBPS)
    }
}

/// Numbers follow one another.
fn assert_unbroken(frames: &[Received]) {
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// F474, size: a share in 1080p under a limit of 720p never reaches the
/// viewer, who receives the first key frame that complies.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_larger_than_the_limit_is_not_relayed() {
    let limits = limits(VideoDefinition::P720, FrameRate::Fps30, 8000);
    let scene = Scene::new(limits, full(P1080, 30)).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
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

/// F474, size: a large picture on the light track is not relayed, and does
/// not disturb the full version.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_large_picture_on_the_light_track_is_not_relayed() {
    let limits = limits(VideoDefinition::P1080, FrameRate::Fps30, 8000);
    let light = |size| Sharing {
        light: Some(Track::new(size, LIGHT_FRAME_RATE, 500)),
        ..full(P1080, 30)
    };
    let scene = Scene::new(limits, light(P1080)).await;
    let view = scene.view(ViewVersion::Light, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_carol, other) = scene.viewer("carole", view).await;
    receives(&other, 20).await;
    receives_nothing(&viewer).await;
    assert!(viewer.snapshot().frames.is_empty());
    assert!(scene.sharer.snapshot().light_requests >= 2);

    scene.sharer.send(light(LIGHT_SHARE_SIZE)).await;
    receives(&viewer, 20).await;
    let stats = viewer.stop().await;
    assert_fit(&stats.frames, LIGHT_SHARE_SIZE);
    assert_eq!(stats.frames[0].units.size, Some(LIGHT_SHARE_SIZE));
    assert_unbroken(&other.stop().await.frames);
    scene.sharer.stop().await;
}

/// What bob receives in 5 seconds of `version` under a limit of 30 pictures
/// per second.
async fn hurried(sharing: Sharing, version: ViewVersion) -> Vec<Received> {
    let limits = limits(VideoDefinition::P1080, FrameRate::Fps30, 8000);
    let scene = Scene::new(limits, sharing).await;
    let view = scene.view(version, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 1).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let stats = viewer.stop().await;
    scene.sharer.stop().await;
    stats.frames
}

/// F474, pace: 60 pictures per second under a limit of 30, or two pictures
/// hidden in each frame, or 30 in the light version, are held at the pace
/// allowed and its margin; the viewer starts again from a key frame.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pace_is_held() {
    let hidden = Sharing {
        full: Track {
            shape: Shape::Doubled,
            ..full(P1080, 30).full
        },
        ..full(P1080, 30)
    };
    let light = Sharing {
        light: Some(Track::new(LIGHT_SHARE_SIZE, 30, 500)),
        ..full(P1080, 30)
    };
    let received = tokio::join!(
        hurried(full(P1080, 60), ViewVersion::Full),
        hurried(hidden, ViewVersion::Full),
        hurried(light, ViewVersion::Light),
    );
    for (frames, pace) in [
        (received.0, PACE_30),
        (received.1, PACE_30),
        (received.2, PACE_LIGHT),
    ] {
        let pictures = pictures(&frames);
        assert_held(&pictures, pace);
        let total: usize = pictures.iter().map(|(_, count)| count).sum();
        assert!(total >= 2 * pace, "the relay keeps going: {total}");
        assert!(assert_resumes_on_keyframes(&frames) >= 1);
    }
}

/// Under a cap of `cap` kbit/s, twice the bitrate allowed in each version:
/// bob receives the full one and carole the light one, held at `light`
/// kbit/s, then carole alone, with the sound.
async fn hold_bitrate(cap: u32, light: u32) {
    let limits = limits(VideoDefinition::P1080, FrameRate::Fps30, cap);
    let sharing = Sharing {
        light: Some(Track::new(LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE, light * 2)),
        audio: true,
        ..Sharing::full(30, cap * 2)
    };
    let scene = Scene::new(limits, sharing).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::On);
    let (mut bob, first) = scene.viewer("bob", view).await;
    let view = scene.view(ViewVersion::Light, ViewAudio::On);
    let (_carol, second) = scene.viewer("carole", view).await;
    receives(&first, 1).await;
    receives(&second, 1).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    // The sound counts with the full version as long as it is served.
    let mut lighter = second.snapshot();
    lighter.audio.clear();
    bob.request(set_views(&[])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let alone = Instant::now();
    tokio::time::sleep(Duration::from_secs(4)).await;

    let per_second = |kbps: u32| usize::try_from(kbps * 125).unwrap();
    let fuller = first.stop().await;
    for (stats, kbps) in [(&fuller, cap), (&lighter, light)] {
        assert_held(&bytes(stats), per_second(kbps));
        let total: usize = bytes(stats).iter().map(|(_, bytes)| bytes).sum();
        assert!(total >= 2 * per_second(kbps), "each version has its own");
        assert!(assert_resumes_on_keyframes(&stats.frames) >= 1);
    }
    let mut after = bytes(&second.stop().await);
    after.retain(|(at, _)| *at >= alone);
    assert!(!after.is_empty());
    assert_held(&after, per_second(light));
    scene.sharer.stop().await;
}

/// F474, bitrate: twice the cap is held at the cap, in each version. That of
/// the light one is the smaller of its own and the cap of the admin.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_bitrate_of_each_version_is_held() {
    let light = LIGHT_SHARE_MAX_KBPS;
    tokio::join!(hold_bitrate(light + 1000, light), hold_bitrate(1000, 1000));
}

/// F474, limit lowered: a client who changes nothing goes on for 2 seconds at
/// most; after that, neither too large a picture nor too many of them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lowered_limit_holds_after_two_seconds() {
    let wide = limits(VideoDefinition::P1080, FrameRate::Fps60, 8000);
    let scene = Scene::new(wide, full(P1080, 60)).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 20).await;

    // The pace first: the size stays allowed.
    let slower = limits(VideoDefinition::P1080, FrameRate::Fps30, 8000);
    let lowered = Instant::now();
    scene.server.server.hold_videos(slower).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let mut frames = viewer.snapshot().frames;
    let during = |frame: &&Received| frame.at > lowered && frame.at < lowered + GRACE;
    let tolerated = frames.iter().filter(during).count();
    assert!(tolerated >= 100, "{tolerated} pictures in the delay");
    frames.retain(|frame| frame.at >= lowered + GRACE + MARGIN);
    assert!(!frames.is_empty(), "the relay keeps going");
    assert_held(&pictures(&frames), PACE_30);

    // Then the size.
    scene.sharer.send(full(P1080, 30)).await;
    receives(&viewer, 20).await;
    let smaller = limits(VideoDefinition::P720, FrameRate::Fps30, 8000);
    let lowered = Instant::now();
    scene.server.server.hold_videos(smaller).await;
    tokio::time::sleep(GRACE + Duration::from_secs(2)).await;
    let last = viewer.snapshot().frames.last().unwrap().at;
    assert!(last > lowered + Duration::from_millis(1500), "delay left");
    assert!(last < lowered + GRACE + MARGIN, "too large for too long");
    scene.sharer.send(full(P720, 30)).await;
    receives(&viewer, 20).await;
    viewer.stop().await;
    scene.sharer.stop().await;
}

/// F474, limit lowered: a client who sets itself within the delay goes on
/// without a cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_who_follows_a_lowered_limit_loses_nothing() {
    let wide = limits(VideoDefinition::P1080, FrameRate::Fps60, 8000);
    let scene = Scene::new(wide, full(P1080, 60)).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 20).await;
    let lower = limits(VideoDefinition::P720, FrameRate::Fps30, 8000);
    scene.server.server.hold_videos(lower).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    scene.sharer.send(full(P720, 30)).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let stats = viewer.stop().await;
    assert_unbroken(&stats.frames);
    let mut sizes = stats.frames.iter().filter_map(|frame| frame.units.size);
    assert_eq!(sizes.next_back(), Some(P720));
    assert!(stats.frames.last().unwrap().at.elapsed() < Duration::from_millis(500));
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

/// F474, witness: a client within the limits, for one minute, with a key frame
/// asked for every 500 ms that it adds to its pace: every picture sent is
/// relayed, in both versions.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_honest_client_loses_no_picture() {
    let limits = limits(VideoDefinition::P1080, FrameRate::Fps30, 3000);
    let sharing = Sharing {
        light: Some(Track::new(LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE, 1200)),
        audio: true,
        extra_keyframes: true,
        ..Sharing::full(30, KBPS)
    };
    let scene = Scene::new(limits, sharing).await;
    let full = scene.view(ViewVersion::Full, ViewAudio::On);
    let light = scene.view(ViewVersion::Light, ViewAudio::On);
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
        let keyframes = stats.frames.iter().filter(|frame| frame.keyframe);
        assert!(keyframes.count() >= 100);
        assert!(stats.frames.len() >= usize::try_from(fps * 60).unwrap() + 90);
        for pair in stats.audio.windows(2) {
            assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
        }
    }
    let last = first.frames.last().unwrap().sequence;
    assert!(last + 1 >= sent.sent.len() as u64, "the end is missing");
    for viewer in [third, fourth] {
        viewer.stop().await;
    }
    scene.sharer.stop().await;
}
