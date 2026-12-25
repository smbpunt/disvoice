//! SPSs that lie, make no sense or are missing, end to end on a real server
//! (F474): nothing of theirs reaches the viewer, and the server goes on.

mod common;
mod screen_common;
mod voice_common;

use std::time::Duration;

use disvoice_protocol::{FrameRate, VideoDefinition, ViewAudio, ViewVersion};
use screen_common::gaps::assert_unbroken_from_keyframe;
use screen_common::scene::{Scene, assert_fit, limits, receives, receives_nothing};
use screen_common::sharing::{Shape, Sharing, Track};
use screen_common::{KBPS, seated, share, watch};

const P720: (u32, u32) = (1280, 720);
const P1080: (u32, u32) = (1920, 1080);

/// Share in 720p whose units say this.
fn shaped(shape: Shape) -> Sharing {
    Sharing {
        full: Track {
            shape,
            ..Track::new(P720, 30, KBPS)
        },
        ..Sharing::full(30, KBPS)
    }
}

async fn scene(shape: Shape) -> Scene {
    let limits = limits(VideoDefinition::P720, FrameRate::Fps30, 8000);
    Scene::new(limits, shaped(shape)).await
}

/// F474: key frames whose SPS is cut short, absurd, or repeated with a larger
/// one among them are not relayed; the video starts again at the first honest
/// one, and the server serves everyone as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lying_sps_is_not_relayed() {
    let scene = scene(Shape::Honest).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (mut bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 10).await;
    for shape in [Shape::Cut, Shape::Absurd, Shape::Repeated(P1080)] {
        let before = scene.sharer.snapshot().keyframes_sent;
        scene.sharer.send(shaped(shape)).await;
        receives_nothing(&viewer).await;
        let tried = scene.sharer.snapshot().keyframes_sent - before;
        assert!(tried >= 2, "{shape:?} was not even tried");
        scene.sharer.send(shaped(Shape::Honest)).await;
        receives(&viewer, 10).await;
    }
    let frames = viewer.stop().await.frames;
    assert_fit(&frames, P720);
    scene.sharer.stop().await;

    let mut carol = seated(&scene.server, "carole", scene.server.lobby).await;
    let other = share(&mut carol, KBPS, false).await;
    scene.server.server.hold_videos(Default::default()).await;
    let viewer = watch(&mut bob, carol.user_id).await;
    receives(&viewer, 10).await;
    viewer.stop().await;
    other.stop().await;
}

/// F474: an SPS larger than the limit, placed outside a key frame, does not
/// pass: only the honest key frames reach the viewer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_sps_outside_a_keyframe_is_read_too() {
    let scene = scene(Shape::Stray(P1080)).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 3).await;
    let stats = viewer.snapshot();
    assert_fit(&stats.frames, P720);
    assert!(stats.frames.iter().all(|frame| frame.keyframe));
    // Within the limit, it changes nothing.
    scene.sharer.send(shaped(Shape::Stray(P720))).await;
    receives(&viewer, 20).await;
    let frames = viewer.stop().await.frames;
    assert!(frames.iter().any(|frame| !frame.keyframe));
    assert_fit(&frames, P720);
    scene.sharer.stop().await;
}

/// F474: several SPSs within the limit are nothing extraordinary.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_repeated_sps_within_the_limit_passes() {
    let scene = scene(Shape::Repeated(P720)).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives(&viewer, 20).await;
    let frames = viewer.stop().await.frames;
    assert_eq!(frames[0].units.size, Some(P720));
    assert_unbroken_from_keyframe(&frames);
    scene.sharer.stop().await;
}

/// F474: key frames without SPS are not relayed as long as none is known.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_keyframe_of_unknown_size_is_not_relayed() {
    let scene = scene(Shape::Bare).await;
    let view = scene.view(ViewVersion::Full, ViewAudio::Off);
    let (_bob, viewer) = scene.viewer("bob", view).await;
    receives_nothing(&viewer).await;
    assert!(viewer.snapshot().frames.is_empty());
    assert!(scene.sharer.snapshot().keyframes_sent >= 2);
    scene.sharer.send(shaped(Shape::Honest)).await;
    receives(&viewer, 10).await;
    let known = viewer.snapshot().frames.len();
    scene.sharer.send(shaped(Shape::Bare)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    receives(&viewer, 10).await;
    let frames = viewer.stop().await.frames;
    let bare = |frame: &&_| {
        let frame: &screen_common::frames::Received = frame;
        frame.keyframe && frame.units.size.is_none()
    };
    assert!(frames[known..].iter().any(|frame| bare(&frame)));
    scene.sharer.stop().await;
}
