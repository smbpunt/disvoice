//! What is displayed decides what is asked for (F465, F467, F468, F487),
//! without a network: sizes reported by the interface, views lowered by the
//! server, windows covered, new session.

use std::time::Duration;

use disvoice_protocol::{
    ServedView, ServedViews, ServerMessage, VideoEvent, VideoSlot, ViewMark, ViewVersion,
};

use super::share::{A, share_commands};
use super::share_watch::{CAROLE, accept_lists, share};
use super::storage::advance;
use super::videos::{FULL, LIGHT, OFF, ON, PAUSED, act, done, everything, sent, wanted, webcam};
use super::{BOB, DISCUSSION, Harness, channel, open_card};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, VideoIntent};
use crate::app::model::{AudioPlan, ShareEvent};
use crate::app::video_plan::DrawnSize;
use crate::app::window_follow::WindowOf;
use crate::audio::HeardShares;
use crate::desktop::{WindowLook, WindowSeen};

/// F468: sizes reported while resizing change the versions once, 250 ms after
/// the first one; the last one counts. A click does not wait.
#[test]
fn a_resize_is_grouped() {
    let mut harness = everything();
    let cam = webcam(BOB);
    done(&mut harness, VideoIntent::Watch(cam));
    assert_eq!(harness.model.videos_settle_in(), None);
    for size in [DrawnSize::Large, DrawnSize::Small, DrawnSize::Large] {
        assert!(act(&mut harness, VideoIntent::Drawn(cam, size)).is_empty());
        advance(&mut harness, Duration::from_millis(100));
        let left = harness.model.videos_settle_in().expect("still waiting");
        assert!(left <= Duration::from_millis(150));
        if left > Duration::ZERO {
            assert!(harness.model.settle_videos(&harness.states).is_empty());
        }
    }
    let commands = harness.model.settle_videos(&harness.states);
    assert_eq!(sent(&commands), Some(vec![(cam, FULL, OFF)]));
    assert_eq!(harness.model.videos_settle_in(), None);
    accept_lists(&mut harness);
    // The view gives back what is known, for the threshold.
    assert_eq!(
        harness.view().share.viewers[0].drawn,
        Some(DrawnSize::Large)
    );
    // The same size again: nothing to wait for.
    act(&mut harness, VideoIntent::Drawn(cam, DrawnSize::Large));
    assert_eq!(harness.model.videos_settle_in(), None);
    act(&mut harness, VideoIntent::Drawn(cam, DrawnSize::Small));
    let commands = act(&mut harness, VideoIntent::Watch(share(CAROLE)));
    let both = vec![(share(CAROLE), FULL, ON), (cam, FULL, OFF)];
    assert_eq!(sent(&commands), Some(both), "at once, not the resize");
}

/// F467: a report of the drawing is no gesture: it closes nothing.
#[test]
fn a_size_reported_leaves_the_open_window() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    harness.intent(open_card(BOB));
    act(
        &mut harness,
        VideoIntent::Drawn(webcam(BOB), DrawnSize::Large),
    );
    assert!(harness.view().modal.is_some());
}

/// F487: a view the server serves less than asked is marked, as long as it
/// is; what is asked does not change.
#[test]
fn a_view_lowered_by_the_server_is_marked_and_still_asked() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    let slow = |harness: &Harness| {
        let view = harness.view();
        view.mosaic().expect("tiles").tiles[0].viewer.slow
    };
    assert!(!slow(&harness));
    let served = |mark, version: Option<ViewVersion>| {
        let view = |version| ServedView {
            slot: VideoSlot::FIRST,
            mark: ViewMark(mark),
            version,
        };
        let views = version.map(view).into_iter().collect();
        let views = ServedViews::new(views).unwrap();
        ServerMessage::Video(VideoEvent::VideoViewsServed { views })
    };
    for (mark, version, marked) in [
        (1, Some(LIGHT), true),
        (1, Some(PAUSED), true),
        (9, Some(PAUSED), false),
        (1, None, false),
        (1, Some(LIGHT), true),
    ] {
        let commands = harness.message(A, served(mark, version));
        assert_eq!(slow(&harness), marked, "{mark} {version:?}");
        assert!(commands.is_empty(), "{commands:?}");
        assert_eq!(wanted(&harness), [(share(BOB), FULL, ON)]);
    }
    // Asked for in light myself: nothing less than wanted any more.
    done(&mut harness, VideoIntent::Watch(share(CAROLE)));
    assert!(!slow(&harness));
}

/// F465: everything covered: the shares fall silent, never the voices.
#[test]
fn a_covered_window_silences_the_shares_and_no_voice() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    let plan = |harness: &Harness| {
        let plan = harness.model.audio_plan(&harness.states);
        plan.expect("in voice")
    };
    let before = plan(&harness);
    assert_ne!(before.shares, HeardShares::default());
    let covered = WindowLook {
        seen: WindowSeen::Covered,
        fullscreen: false,
        overlapped: false,
    };
    let report = VideoIntent::Window(WindowOf::Main, Some(covered));
    act(&mut harness, report);
    advance(&mut harness, Duration::from_millis(300));
    harness.model.settle_videos(&harness.states);
    assert_eq!(wanted(&harness), [(share(BOB), PAUSED, OFF)]);
    let after = plan(&harness);
    assert_eq!(after.shares, HeardShares::default());
    let voices = AudioPlan {
        shares: before.shares.clone(),
        ..after
    };
    assert_eq!(voices, before);
}

/// Session lost: the new one is told everything again, hidden videos
/// included.
#[test]
fn a_new_session_is_told_everything() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    accept_lists(&mut harness);
    let lost = ShareEvent::SessionLost;
    let commands = harness.model.share_event(lost, &harness.states);
    let views = harness.model.share.views.wanted().clone();
    let again = [
        ShareCommand::Receive { server: A, views },
        ShareCommand::Hide(vec![share(BOB), webcam(BOB)]),
    ];
    assert_eq!(share_commands(&commands), again);
    assert_eq!(sent(&commands), Some(wanted(&harness)));
    assert!(harness.view().share.viewers.iter().all(|v| v.waiting));
}
