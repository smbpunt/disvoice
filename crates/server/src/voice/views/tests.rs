//! Tests of the views and of who needs what.

use disvoice_protocol::{VideoSlot, ViewMark};

use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

/// Full view of the share of user 1, on the first slot.
fn full() -> VideoView {
    VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark(200),
        user_id: user(1),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

fn webcam() -> VideoView {
    VideoView {
        slot: slot(3),
        kind: VideoKind::Webcam,
        audio: ViewAudio::Off,
        ..full()
    }
}

/// Answer to this list, sent by user 2.
fn answer(views: Vec<VideoView>) -> Result<(), ErrorCode> {
    check(user(2), &VideoViews::new(views).unwrap())
}

/// F461: up to the three shares of the channel, and all its webcams.
#[test]
fn a_full_mosaic_is_accepted() {
    let share = |index: u64| VideoView {
        slot: slot(index),
        user_id: user(10 + index),
        version: ViewVersion::Light,
        ..full()
    };
    let camera = |index: u64| VideoView {
        slot: slot(index),
        user_id: user(10 + index),
        ..webcam()
    };
    let mosaic: Vec<_> = (0..3).map(share).chain((3..19).map(camera)).collect();
    assert_eq!(answer(mosaic), Ok(()));
    let both = vec![full(), webcam()];
    assert_eq!(answer(both), Ok(()), "share and webcam of one person");
    assert_eq!(answer(Vec::new()), Ok(()));
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full()
    };
    assert_eq!(answer(vec![paused]), Ok(()));
}

#[test]
fn inconsistent_lists_are_refused() {
    let base = full();
    let second = VideoView {
        slot: slot(1),
        user_id: user(3),
        ..base
    };
    assert_eq!(answer(vec![base, second]), Ok(()));
    for (what, user_id, slot) in [
        ("oneself", user(2), slot(1)),
        ("same video", user(1), slot(1)),
        ("same slot", user(3), slot(0)),
        ("share on a webcam slot", user(3), slot(3)),
    ] {
        let view = VideoView {
            user_id,
            slot,
            ..base
        };
        let list = vec![base, view];
        assert_eq!(answer(list), Err(ErrorCode::InvalidState), "{what}");
    }
    for (what, view) in [
        (
            "webcam on a share slot",
            VideoView {
                slot: slot(1),
                ..webcam()
            },
        ),
        (
            "webcam with sound",
            VideoView {
                audio: ViewAudio::On,
                ..webcam()
            },
        ),
        (
            "paused with sound",
            VideoView {
                version: ViewVersion::Paused,
                ..base
            },
        ),
    ] {
        assert_eq!(answer(vec![view]), Err(ErrorCode::InvalidState), "{what}");
    }
}

/// F468: a version is asked for as long as one view wants it; a paused
/// view (F465) wants none.
#[test]
fn versions_follow_the_views() {
    let video = VideoId::share(user(1));
    let light = VideoView {
        version: ViewVersion::Light,
        ..full()
    };
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full()
    };
    let mut views = Views::default();
    let asked = |views: &Views| {
        [VideoVersion::Full, VideoVersion::Light].map(|version| views.asks_for(video, version))
    };
    assert_eq!(asked(&views), [false, false]);
    views.set(user(2), vec![full()]);
    views.set(user(3), vec![light]);
    assert_eq!(asked(&views), [true, true]);
    assert!(!views.asks_for(VideoId::share(user(9)), VideoVersion::Full));
    views.set(user(2), vec![paused]);
    assert_eq!(asked(&views), [false, true]);
    views.left(user(3));
    assert_eq!(asked(&views), [false, false]);
    views.set(user(2), vec![full()]);
    views.stopped(video);
    assert_eq!(asked(&views), [false, false]);
    assert!(views.lists.is_empty());
}

/// F487: a lowered view needs the version it receives; a sound alone still
/// needs one, a cut view none. It no longer counts once its slot shows
/// another video, or once its viewer pauses it or leaves.
#[test]
fn a_lowered_view_needs_what_it_receives() {
    let video = VideoId::share(user(1));
    let mut views = Views::default();
    let lower = |views: &mut Views, version, sound| {
        let lowered = LoweredView {
            slot: full().slot,
            mark: full().mark,
            version,
            sound,
        };
        let (viewer, lowered) = (user(2), vec![lowered]);
        views.lower(ViewsLowered { viewer, lowered });
    };
    let asked = |views: &Views| {
        [VideoVersion::Full, VideoVersion::Light].map(|version| views.asks_for(video, version))
    };
    views.set(user(2), vec![full()]);
    lower(&mut views, Some(VideoVersion::Light), true);
    assert_eq!(asked(&views), [false, true]);
    lower(&mut views, None, true);
    assert_eq!(asked(&views), [false, true]);
    lower(&mut views, None, false);
    assert_eq!(asked(&views), [false, false]);
    views.set(user(3), vec![full()]);
    assert_eq!(asked(&views), [true, false], "each viewer apart");
    views.left(user(3));

    let next = VideoView {
        mark: ViewMark(201),
        ..full()
    };
    views.set(user(2), vec![next]);
    assert_eq!(asked(&views), [true, false]);
    lower(&mut views, Some(VideoVersion::Light), true);
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full()
    };
    views.set(user(2), vec![paused]);
    assert_eq!(asked(&views), [false, false]);
    views.set(user(2), vec![full()]);
    let (viewer, lowered) = (user(2), Vec::new());
    views.lower(ViewsLowered { viewer, lowered });
    assert_eq!(asked(&views), [true, false]);
    assert!(views.lowered.is_empty());
}

/// F460: a paused view still watches; a webcam is not a share.
#[test]
fn the_watchers_of_a_share_include_the_paused_ones() {
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..full()
    };
    let mut views = Views::default();
    views.set(user(4), vec![full(), webcam()]);
    views.set(user(3), vec![webcam()]);
    views.set(user(2), vec![paused]);
    assert_eq!(views.watchers(user(1)), [user(2), user(4)]);
    assert!(views.watchers(user(4)).is_empty());
    views.left(user(2));
    assert_eq!(views.watchers(user(1)), [user(4)]);
    views.stopped(VideoId::share(user(1)));
    assert!(views.watchers(user(1)).is_empty());
    assert!(views.asks_for(VideoId::webcam(user(1)), VideoVersion::Full));
}
