//! F533 where the video has a window of its own or fills a screen: only that
//! window counts. Whatever the main one shows, it goes on; whatever hides its
//! own pauses it, here only.

use super::super::DISCUSSION;
use super::visibility::{SEEN, hides_in, looks, modal, over, window};
use super::windows::{apart, go, page};
use super::*;
use crate::app::modal::Modal;
use crate::app::model::share_viewer::ViewerMove;
use crate::app::overlay::Overlay;
use crate::app::video_plan::PlayerHidden;
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};

const IN_SIGHT: WindowLook = WindowLook {
    seen: WindowSeen::Visible,
    fullscreen: false,
    overlapped: false,
};

fn fullscreen(role: Role) -> Rig {
    let mut rig = apart(role);
    go(&mut rig, ViewerMove::ToggleFullscreen);
    rig.run(3);
    rig.sent.clear();
    rig.calls.clear();
    rig
}

/// A window of its own: its name, a video watched there, and who it is for the
/// system and for the player.
type Own = (&'static str, fn(Role) -> Rig, WindowOf, PlayerWindow);

/// The two a video can have.
fn both() -> [Own; 2] {
    [
        (
            "apart",
            apart,
            WindowOf::PlayerSeparate,
            PlayerWindow::Separate,
        ),
        (
            "fullscreen",
            fullscreen,
            WindowOf::PlayerFullscreen,
            PlayerWindow::Fullscreen,
        ),
    ]
}

/// Still playing, never interrupted, and nothing said to the server.
fn goes_on(rig: &mut Rig, name: &str) {
    rig.run(2);
    assert_eq!(rig.seen(), SEEN, "{name}");
    assert_eq!(rig.status(), Some(PlayerStatus::Playing), "{name}");
    assert!(page(rig).is_some(), "{name}");
    let paused = FakeCall::Ordered(PlayerOrder::Pause);
    assert!(!rig.calls.contains(&paused), "{name}");
    let left =
        |request: &PlaybackRequest| matches!(request, PlaybackRequest::UnwatchPlayback { .. });
    assert!(!rig.sent.iter().any(left), "{name}");
}

/// "elle joue quand le chat ou un autre serveur est affiché dans la fenêtre
/// principale."
#[test]
fn it_plays_whatever_the_main_window_displays() {
    type Screen = (&'static str, fn(&mut Rig));
    let screens: [Screen; 5] = [
        ("chat", |rig| {
            rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
        }),
        ("home", |rig| rig.intent(Intent::OpenHome)),
        ("settings", |rig| rig.intent(Intent::OpenSettings)),
        ("another server", |rig| {
            rig.harness.connect_in_background(2, "Beta", Role::Member);
            rig.intent(Intent::SelectServer(crate::servers::ServerId(2)));
        }),
        ("a question", modal_removal),
    ];
    for (place, start, _, _) in both() {
        for (name, show) in screens {
            let mut rig = start(Role::Member);
            show(&mut rig);
            goes_on(&mut rig, &format!("{place}, {name}"));
        }
    }
}

fn modal_removal(rig: &mut Rig) {
    modal(Modal::ConfirmRemoval(A))(rig);
}

/// What opens over the call is not over the video.
#[test]
fn it_plays_under_no_overlay_of_the_main_window() {
    for (place, start, _, _) in both() {
        let mut reaching = 0;
        for overlay in Overlay::ALL {
            if let Some((open, _)) = over(overlay) {
                let mut rig = start(Role::Member);
                open(&mut rig);
                goes_on(&mut rig, &format!("{place}, {overlay:?}"));
                reaching += 1;
            }
        }
        assert_eq!(reaching, 5);
    }
}

/// The main window minimized, or behind a fullscreen on another screen: the
/// video has its own.
#[test]
fn it_plays_without_the_main_window_in_sight() {
    for (place, start, _, _) in both() {
        for seen in [WindowSeen::Reduced, WindowSeen::Covered] {
            let mut rig = start(Role::Member);
            window(&mut rig, seen);
            goes_on(&mut rig, &format!("{place}, main {seen:?}"));
        }
    }
}

/// "se met en pause si elle est réduite ou cachée, ou si quelque chose de
/// Disvoice la couvre"; back, it is where the others are.
#[test]
fn its_own_window_out_of_sight_pauses_it() {
    let looks_so = |seen, overlapped| WindowLook {
        seen,
        fullscreen: false,
        overlapped,
    };
    let cases = [
        (
            "minimized or hidden",
            PlayerHidden::WindowReduced,
            looks_so(WindowSeen::Reduced, false),
        ),
        (
            "behind a fullscreen",
            PlayerHidden::BehindFullscreen,
            looks_so(WindowSeen::Covered, false),
        ),
        (
            "under a window",
            PlayerHidden::UnderWindow,
            looks_so(WindowSeen::Visible, true),
        ),
    ];
    for (place, start, own, _) in both() {
        for (name, why, look) in cases {
            hides_in(
                start(Role::Member),
                &format!("{place}, {name}"),
                why,
                (
                    move |rig: &mut Rig| looks(rig, own, look),
                    move |rig: &mut Rig| looks(rig, own, IN_SIGHT),
                ),
            );
        }
    }
}

/// F532: too small, it does not play there either.
#[test]
fn its_own_window_too_small_pauses_it() {
    for (place, start, _, at) in both() {
        hides_in(
            start(Role::Member),
            place,
            PlayerHidden::NoRoom,
            (
                move |rig: &mut Rig| rig.act(PlaybackIntent::Room(at, PlayerRoom::TooSmall)),
                move |rig: &mut Rig| rig.act(PlaybackIntent::Room(at, PlayerRoom::Enough)),
            ),
        );
    }
}

/// F530: apart too, freed after a minute out of sight; its window stays, and
/// the video opens there again.
#[test]
fn it_is_freed_after_a_minute_out_of_sight() {
    let mut rig = apart(Role::Member);
    let reduced = WindowLook {
        seen: WindowSeen::Reduced,
        ..IN_SIGHT
    };
    looks(&mut rig, WindowOf::PlayerSeparate, reduced);
    rig.run(62);
    assert_eq!(rig.host.open_now(), 0);
    assert!(page(&rig).is_some());
    looks(&mut rig, WindowOf::PlayerSeparate, IN_SIGHT);
    assert_eq!(rig.host.open_now(), 1);
}

/// F533: the next video never opens in a window out of sight.
#[test]
fn the_next_video_waits_for_its_window() {
    let mut rig = apart(Role::Member);
    let under = WindowLook {
        overlapped: true,
        ..IN_SIGHT
    };
    looks(&mut rig, WindowOf::PlayerSeparate, under);
    rig.play(8);
    rig.run(3);
    assert_eq!(rig.host.open_now(), 0);
    looks(&mut rig, WindowOf::PlayerSeparate, IN_SIGHT);
    assert_eq!(rig.host.open_now(), 1);
}

/// F489: it keeps the screen on, whatever the main window displays.
#[test]
fn the_screen_stays_on_while_it_plays_apart() {
    let mut rig = apart(Role::Member);
    rig.intent(Intent::OpenHome);
    let awake = |rig: &Rig| rig.harness.model.wants_screen_awake(&rig.harness.states);
    assert!(awake(&rig));
    let reduced = WindowLook {
        seen: WindowSeen::Reduced,
        ..IN_SIGHT
    };
    looks(&mut rig, WindowOf::PlayerSeparate, reduced);
    assert!(!awake(&rig));
}
