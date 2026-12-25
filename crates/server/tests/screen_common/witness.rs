//! Witness of the limits (F474): what an honest client sends is relayed whole.

use std::time::Duration;

use disvoice_protocol::{LIGHT_FRAME_RATE, VideoView, ViewMark};
use tokio::time::sleep;

use super::frames::Stats;
use super::gaps::{assert_sound_unbroken, assert_unbroken};
use super::scene::{Scene, receives};
use crate::voice_common::{Member, set_views};

/// The witness lasts one minute at least, and until both versions had that
/// many pictures, plus the key frames asked for: a loaded machine takes
/// longer, but proves as much.
const MINUTE: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(120);

/// Key frames asked for in the minute, at least: one every 500 ms, less the
/// time to ask.
const KEYFRAMES: usize = 100;

/// Pictures per second of the full versions.
const FULL_RATE: u32 = 30;

/// Has a key frame asked for every 500 ms, by new marks, without end.
async fn restless(mut member: Member, view: VideoView) {
    let mut ticks = tokio::time::interval(Duration::from_millis(500));
    let mut mark = 0u8;
    loop {
        ticks.tick().await;
        mark = mark.wrapping_add(1);
        let view = VideoView {
            mark: ViewMark(mark),
            ..view
        };
        member.request(set_views(&[view])).await.unwrap();
    }
}

/// Pictures and key frames of a minute at this rate, all received?
fn complete(stats: &Stats, rate: u32) -> bool {
    let keyframes = stats.frames.iter().filter(|frame| frame.keyframe);
    let least = usize::try_from(rate * 60).unwrap() + 90;
    stats.frames.len() >= least && keyframes.count() >= KEYFRAMES
}

/// Every picture and sound sent for one minute in this scene is relayed, in
/// both versions, while others have a key frame asked for every 500 ms.
pub async fn assert_loses_nothing(scene: Scene, full: VideoView, light: VideoView) {
    let (_bob, first) = scene.viewer("bob", full).await;
    let (_carol, second) = scene.viewer("carole", light).await;
    let (dave, third) = scene.viewer("dave", full).await;
    let (erin, fourth) = scene.viewer("erin", light).await;
    for viewer in [&first, &second] {
        receives(viewer, 1).await;
    }
    let asked = |stats: &Stats| {
        let least = KEYFRAMES as u64;
        stats.keyframe_requests >= least && stats.light_requests >= least
    };
    let minute = async {
        sleep(MINUTE).await;
        let first = first.wait_until(PATIENCE, |stats| complete(stats, FULL_RATE));
        assert!(first.await, "full version incomplete");
        let second = second.wait_until(PATIENCE, |stats| complete(stats, LIGHT_FRAME_RATE));
        assert!(second.await, "light version incomplete");
        assert!(scene.sharer.wait_until(PATIENCE, asked).await, "not asked");
    };
    tokio::select! {
        () = minute => {}
        () = restless(dave, full) => {}
        () = restless(erin, light) => {}
    }
    let sent = scene.sharer.snapshot().sent.len() as u64;
    sleep(Duration::from_millis(200)).await;
    let (first, second) = (first.stop().await, second.stop().await);
    for stats in [&first, &second] {
        assert_unbroken(&stats.frames);
        assert_sound_unbroken(&stats.audio);
    }
    let last = first.frames.last().unwrap().sequence;
    assert!(last + 1 >= sent, "the end is missing");
    for viewer in [third, fourth] {
        viewer.stop().await;
    }
    scene.sharer.stop().await;
}
