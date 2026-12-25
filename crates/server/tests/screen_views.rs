//! Several shares watched at once, their versions and their marks, end to end
//! on a real server (F461, F465, F466, F468). Losses of a viewer and change
//! of source: `screen_changes.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::time::Duration;

use disvoice_protocol::{
    LIGHT_FRAME_RATE, LIGHT_SHARE_SIZE, UserId, VideoKind, VideoSlot, VideoVersion, VideoView,
    ViewAudio, ViewMark, ViewVersion,
};
use screen_common::frames::{Received, Stats, frames_from};
use screen_common::sharing::Track;
use screen_common::{
    KBPS, MEDIA_WAIT, Part, ScreenClient, Sharing, assert_no_screen_signaling, next_versions,
    seated, share, share_as,
};
use voice_common::{full_view, set_views, start};

/// Both versions, with the sound.
const COMPLETE: Sharing = Sharing {
    light: Some(Track::new(LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE, KBPS / 8)),
    audio: true,
    ..Sharing::full(30, KBPS)
};

/// Full view of the share of `sharer` on this slot, under this mark.
fn view(index: u64, mark: u8, sharer: UserId) -> VideoView {
    VideoView {
        slot: VideoSlot::new(index).unwrap(),
        mark: ViewMark(mark),
        ..full_view(sharer)
    }
}

/// Numbers follow one another from a key frame on.
fn assert_unbroken(frames: &[Received]) {
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// The sound frames received follow one another.
fn assert_sound_unbroken(stats: &Stats) {
    for pair in stats.audio.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// F461: a single client watches the three shares of its channel, each on its
/// slot, picture and sound under its own mark; removing one leaves the others
/// untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_shares_are_watched_at_once() {
    let server = start().await;
    let mut sharers = Vec::new();
    for name in ["alice", "carole", "dave"] {
        let mut member = seated(&server, name, server.lobby).await;
        let client = share(&mut member, KBPS, true).await;
        sharers.push((member, client));
    }
    let mut bob = seated(&server, "bob", server.lobby).await;
    let views: Vec<VideoView> = (0..3)
        .zip([200, 0, 255])
        .zip(&sharers)
        .map(|((index, mark), (sharer, _))| view(index, mark, sharer.user_id))
        .collect();
    bob.request(set_views(&views)).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::WideViewer).await;
    let ids: Vec<UserId> = views.iter().map(|view| view.user_id).collect();
    let enough = |stats: &Stats| {
        ids.iter().all(|id| {
            let sounds = stats.audio.iter().filter(|sound| sound.sharer == id.get());
            frames_from(stats, *id) >= 30 && sounds.count() >= 25
        })
    };
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);

    bob.request(set_views(&[views[0], views[2]])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let removed = viewer.snapshot();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let stats = viewer.stop().await;
    assert_eq!(frames_from(&stats, ids[1]), frames_from(&removed, ids[1]));
    for (index, view) in (0..).zip(&views) {
        let sharer = view.user_id.get();
        let frames = stats.on_slot(index);
        assert_unbroken(&frames);
        for frame in &frames {
            assert_eq!((frame.sharer, frame.mark), (sharer, Some(view.mark)));
        }
        let sounds = stats.audio.iter().filter(|sound| sound.slot == index);
        for sound in sounds {
            assert_eq!((sound.sharer, sound.mark), (sharer, Some(view.mark)));
        }
    }
    for id in [ids[0], ids[2]] {
        assert!(frames_from(&stats, id) >= frames_from(&removed, id) + 20);
    }
    for (_, client) in sharers {
        client.stop().await;
    }
}

/// F468: a change of version renegotiates nothing, keeps the previous picture
/// until the key frame of the new one, and leaves no gap in the sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_version_cuts_neither_picture_nor_sound() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share_as(&mut alice, COMPLETE).await;
    let full = view(0, 7, alice.user_id);
    let light = VideoView {
        version: ViewVersion::Light,
        ..full
    };
    bob.request(set_views(&[full])).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::Viewer).await;
    let count = |stats: &Stats, version| {
        let frames = stats.frames.iter();
        frames.filter(|frame| frame.version == version).count()
    };
    for (view, version) in [
        (full, VideoVersion::Full),
        (light, VideoVersion::Light),
        (full, VideoVersion::Full),
    ] {
        let before = count(&viewer.snapshot(), version);
        bob.request(set_views(&[view])).await.unwrap();
        let enough = |stats: &Stats| count(stats, version) >= before + 20;
        assert!(viewer.wait_until(MEDIA_WAIT, enough).await, "{version:?}");
    }
    assert_no_screen_signaling(&mut bob).await;
    let stats = viewer.stop().await;
    let mut runs: Vec<Vec<Received>> = Vec::new();
    for frame in &stats.frames {
        assert_eq!(frame.mark, Some(ViewMark(7)));
        match runs.last_mut() {
            Some(run) if run[0].version == frame.version => run.push(*frame),
            _ => runs.push(vec![*frame]),
        }
    }
    assert_eq!(runs.len(), 3, "one version after the other");
    for run in &runs {
        assert_unbroken(run);
    }
    // The light version takes one picture of the source out of two: none of
    // those it takes is missing where one version gives way to the other.
    let rank = |frame: &Received| match frame.version {
        VideoVersion::Full => frame.sequence,
        VideoVersion::Light => frame.sequence * 2,
    };
    for pair in runs.windows(2) {
        let last = rank(pair[0].last().unwrap());
        assert!(rank(&pair[1][0]) <= last + 2, "hole after {last}");
    }
    assert!(stats.audio.len() >= 50);
    assert_sound_unbroken(&stats);
    sharer.stop().await;
}

/// F468: the sharer alone learns which versions someone receives; a version
/// nobody receives any more is withdrawn, and the server relays it no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_version_nobody_receives_is_withdrawn() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let sharer = share_as(&mut alice, COMPLETE).await;
    let full = view(0, 1, alice.user_id);
    let light = VideoView {
        version: ViewVersion::Light,
        ..full
    };
    let (only_full, only_light) = ([VideoVersion::Full], [VideoVersion::Light]);
    bob.request(set_views(&[full])).await.unwrap();
    assert_eq!(next_versions(&mut alice).await, only_full);
    carol.request(set_views(&[light])).await.unwrap();
    let both = [VideoVersion::Full, VideoVersion::Light];
    assert_eq!(next_versions(&mut alice).await, both);
    bob.request(set_views(&[])).await.unwrap();
    assert_eq!(next_versions(&mut alice).await, only_light);
    // Carol leaves voice: nothing is wanted any more, sound included.
    let leave = disvoice_protocol::ClientMessage::LeaveVoice;
    carol.request(leave).await.unwrap();
    assert_eq!(next_versions(&mut alice).await, []);
    sharer.stop().await;
}

/// F465, F466: paused, a view receives neither picture nor sound, and its
/// version is no longer wanted; resumed, it starts from a key frame.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paused_view_receives_nothing_then_resumes_on_a_keyframe() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let active = view(0, 1, alice.user_id);
    bob.request(set_views(&[active])).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::Viewer).await;
    let enough = |stats: &Stats| stats.frames.len() >= 10 && stats.audio.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    assert_eq!(next_versions(&mut alice).await, [VideoVersion::Full]);

    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..active
    };
    bob.request(set_views(&[paused])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = viewer.snapshot();
    assert_eq!(next_versions(&mut alice).await, []);
    let during = viewer.snapshot();
    assert_eq!(during.frames.len(), before.frames.len());
    assert_eq!(during.audio.len(), before.audio.len());

    bob.request(set_views(&[active])).await.unwrap();
    assert_eq!(next_versions(&mut alice).await, [VideoVersion::Full]);
    let resumed = |stats: &Stats| {
        stats.frames.len() >= before.frames.len() + 10
            && stats.audio.len() >= before.audio.len() + 10
    };
    assert!(viewer.wait_until(MEDIA_WAIT, resumed).await);
    let stats = viewer.stop().await;
    assert_unbroken(&stats.frames[before.frames.len()..]);
    let first = stats.frames[before.frames.len()];
    assert!(stats.audio[before.audio.len()].at >= first.at);
    sharer.stop().await;
}

/// F461: views on videos that are not there (unknown, of another channel,
/// never turned on) are ignored; the others of the list are served.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_view_on_an_absent_video_is_ignored() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut elsewhere = seated(&server, "carole", server.other).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let other = share(&mut elsewhere, KBPS, true).await;
    let webcam = VideoView {
        kind: VideoKind::Webcam,
        audio: ViewAudio::Off,
        ..view(3, 4, alice.user_id)
    };
    let list = [
        view(0, 1, elsewhere.user_id),
        view(1, 2, UserId::new(999).unwrap()),
        view(2, 3, alice.user_id),
        webcam,
    ];
    bob.request(set_views(&list)).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::WideViewer).await;
    let enough = |stats: &Stats| stats.on_slot(2).len() >= 30;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    let stats = viewer.stop().await;
    assert_eq!(stats.frames.len(), stats.on_slot(2).len());
    assert_eq!(frames_from(&stats, elsewhere.user_id), 0);
    assert_unbroken(&stats.frames);
    sharer.stop().await;
    other.stop().await;
}

/// F461: the largest session, 27 lines, is accepted and served.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_of_27_lines_is_served() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let views = [view(2, 9, alice.user_id)];
    bob.request(set_views(&views)).await.unwrap();
    let viewer = ScreenClient::open(&mut bob, Part::Everything).await;
    let enough = |stats: &Stats| stats.on_slot(2).len() >= 10 && stats.audio.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    viewer.stop().await;
    sharer.stop().await;
}
