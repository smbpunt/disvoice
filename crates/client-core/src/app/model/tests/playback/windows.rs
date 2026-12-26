//! The video in a window of its own and in fullscreen (F535): the passages,
//! what closes everything, and what each window offers.

use super::super::DISCUSSION;
use super::visibility::{looks, modal, window};
use super::watch::watch_of;
use super::*;
use crate::app::modal::Modal;
use crate::app::model::share_viewer::{ViewerMove, ViewerOrigin, ViewerPlace};
use crate::app::video_plan::PlayerHidden;
use crate::app::view::PlayerWindowView;
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};
use ViewerMove::{BringBack, ExitFullscreen, OpenWindow, ToggleFullscreen};

pub(super) const APART: ViewerPlace = ViewerPlace::Window;
const FULL: ViewerPlace = ViewerPlace::Fullscreen(ViewerOrigin::Call);
const FULL_APART: ViewerPlace = ViewerPlace::Fullscreen(ViewerOrigin::Window);

pub(super) fn page(rig: &Rig) -> Option<PlayerWindowView> {
    rig.harness.view().player_window.map(|view| *view)
}

pub(super) fn place(rig: &Rig) -> ViewerPlace {
    page(rig).map_or(ViewerPlace::Call, |page| page.place)
}

/// Goes to another window as the interface does: the one left no longer lays
/// the player, the next one does once drawn.
pub(super) fn go(rig: &mut Rig, action: ViewerMove) {
    let before = PlayerWindow::from(place(rig));
    rig.act(PlaybackIntent::Move(action));
    let after = PlayerWindow::from(place(rig));
    if after != before {
        rig.act(PlaybackIntent::Room(before, PlayerRoom::Unknown));
        rig.act(PlaybackIntent::Room(after, PlayerRoom::Enough));
        rig.ready();
    }
}

/// Watching, the video in its window.
pub(super) fn apart(role: Role) -> Rig {
    let mut rig = Rig::watching(role);
    go(&mut rig, OpenWindow);
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    rig.sent.clear();
    rig.calls.clear();
    rig
}

/// Every window closed, nothing playing, and nothing that opens by itself.
fn nothing_left(rig: &mut Rig, name: &str) {
    assert_eq!((page(rig), rig.status()), (None, None), "{name}");
    assert_eq!(rig.host.open_now(), 0, "{name}");
    let opened = rig.host.opened();
    rig.run(3);
    assert_eq!(rig.host.opened(), opened, "{name}");
}

/// F534, F535: from a window to another, whoever controls the video: the player
/// of the first is freed before the second opens, which joins the others where
/// they are. Nothing is asked for everyone on the way.
#[test]
fn the_player_goes_from_a_window_to_another() {
    for role in [Role::Member, Role::Admin] {
        let mut rig = Rig::watching(role);
        let path = [
            (OpenWindow, APART),
            (ToggleFullscreen, FULL_APART),
            (ExitFullscreen, APART),
            (ToggleFullscreen, FULL_APART),
            (ToggleFullscreen, APART),
            (BringBack, ViewerPlace::Call),
            (ToggleFullscreen, FULL),
            (ExitFullscreen, ViewerPlace::Call),
        ];
        let start = rig.position.as_secs_f64();
        for (step, (action, expected)) in path.into_iter().enumerate() {
            let name = format!("{role:?} {step} {action:?}");
            rig.sent.clear();
            let from = PlayerWindow::from(place(&rig));
            rig.act(PlaybackIntent::Move(action));
            assert_eq!(place(&rig), expected, "{name}");
            assert_eq!(rig.host.open_now(), 0, "{name}: freed at once");
            let to = PlayerWindow::from(expected);
            rig.act(PlaybackIntent::Room(from, PlayerRoom::Unknown));
            assert_eq!(rig.host.open_now(), 0, "{name}: not laid yet");
            rig.act(PlaybackIntent::Room(to, PlayerRoom::Enough));
            assert_eq!(rig.host.open_now(), 1, "{name}");
            rig.ready();
            rig.run(5);
            assert_eq!(rig.status(), Some(PlayerStatus::Playing), "{name}");
            let there = rig.position.as_secs_f64() - start;
            let expected = 5.0 * (step as f64 + 1.0);
            assert!((there - expected).abs() < 1.5, "{name}: {there}");
            let entry_id = entry_id(7);
            let [
                PlaybackRequest::UnwatchPlayback { .. },
                PlaybackRequest::WatchPlayback { entry_id: watched },
                rest @ ..,
            ] = &*rig.sent
            else {
                panic!("{name}: {:?}", rig.sent);
            };
            assert_eq!(*watched, entry_id);
            let orders = |request: &PlaybackRequest| {
                matches!(request, PlaybackRequest::ControlPlayback { .. })
            };
            assert!(!rest.iter().any(orders), "{name}: {rest:?}");
        }
        assert_eq!((rig.host.opened(), rig.host.most_at_once()), (9, 1));
    }
}

/// What the closed player still says is not a gesture either.
#[test]
fn the_last_words_of_the_closed_player_are_ignored() {
    let mut rig = Rig::watching(Role::Admin);
    let closed = PlayerId(1);
    let paused = PlayerSample {
        state: PlayerState::Paused,
        ..rig.sample()
    };
    rig.act(PlaybackIntent::Move(OpenWindow));
    rig.sent.clear();
    rig.act(PlaybackIntent::Player(closed, PlayerEvent::Sample(paused)));
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Separate,
        PlayerRoom::Enough,
    ));
    rig.act(PlaybackIntent::Player(closed, PlayerEvent::Sample(paused)));
    assert_eq!(rig.sent, []);
}

/// F534: a pause for myself is not lost on the way.
#[test]
fn a_pause_for_myself_goes_with_the_video() {
    let mut rig = Rig::watching(Role::Member);
    rig.playing = false;
    rig.run(2);
    assert_eq!(rig.status(), Some(PlayerStatus::Alone));
    go(&mut rig, OpenWindow);
    rig.run(3);
    assert_eq!(
        (rig.playing, rig.status()),
        (false, Some(PlayerStatus::Alone))
    );
}

/// F535: the next video of the queue opens where the one before was; music has
/// nothing to show there, and does not take it back to the call.
#[test]
fn the_whole_queue_stays_in_its_window() {
    let mut rig = apart(Role::Member);
    rig.play(8);
    assert_eq!((place(&rig), rig.host.open_now()), (APART, 1));
    go(&mut rig, ToggleFullscreen);
    let music = item(9, PlaybackMedia::Music, BOB);
    rig.changed(Some(current(music, PlaybackState::Playing, 0)));
    assert_eq!((page(&rig), rig.host.open_now()), (None, 0));
    let unknown = |window| PlaybackIntent::Room(window, PlayerRoom::Unknown);
    rig.act(unknown(PlayerWindow::Fullscreen));
    rig.play(10);
    assert_eq!(place(&rig), APART, "not in fullscreen by itself");
    assert_eq!(rig.host.open_now(), 0);
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Separate,
        PlayerRoom::Enough,
    ));
    assert_eq!((rig.host.open_now(), rig.host.most_at_once()), (1, 1));
}

/// F530, F535: whatever ends the video closes its windows with it.
#[test]
fn nothing_outlives_the_video() {
    type End = (&'static str, fn(&mut Rig));
    let ends: [End; 6] = [
        ("stop watching", |rig| rig.act(PlaybackIntent::Stop)),
        ("end of the queue", |rig| rig.changed(None)),
        ("channel left", |rig| {
            rig.harness.states.voice = None;
            rig.intent(Intent::LeaveVoice);
        }),
        ("disconnected", |rig| {
            rig.harness.states.voice = None;
            let status =
                crate::servers::ConnectionStatus::Stopped(crate::servers::StopReason::Kicked);
            rig.event(ServerEventKind::Status(status));
        }),
        ("quit", |rig| {
            rig.harness.states.voice = None;
            rig.intent(Intent::Quit);
            rig.settle();
        }),
        ("agreement withdrawn", |rig| {
            rig.act(PlaybackIntent::WithdrawAgreement);
        }),
    ];
    for (name, end) in ends {
        let mut rig = apart(Role::Member);
        end(&mut rig);
        nothing_left(&mut rig, name);
        let mut rig = apart(Role::Member);
        go(&mut rig, ToggleFullscreen);
        end(&mut rig);
        nothing_left(&mut rig, name);
    }
    // Asked for again, the video is back in the call.
    let mut rig = apart(Role::Member);
    rig.act(PlaybackIntent::Stop);
    rig.act(PlaybackIntent::Watch);
    assert_eq!(place(&rig), ViewerPlace::Call);
}

/// F533, F535: the main window put away takes the windows of the video with
/// it, and nothing plays, not even for a moment; back, the video is in the
/// call.
#[test]
fn the_main_window_put_away_closes_them() {
    for full in [false, true] {
        let mut rig = apart(Role::Member);
        // As before the first move: the call view had room.
        rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));
        if full {
            go(&mut rig, ToggleFullscreen);
            rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));
        }
        rig.act(PlaybackIntent::MainWindowClosed);
        assert_eq!((page(&rig), rig.host.open_now()), (None, 0), "{full}");
        let why = PlayerHidden::WindowReduced;
        assert_eq!(rig.status(), Some(PlayerStatus::Hidden(why)));
        window(&mut rig, WindowSeen::Reduced);
        rig.run(5);
        assert_eq!(rig.host.open_now(), 0);
        window(&mut rig, WindowSeen::Visible);
        assert_eq!(rig.host.open_now(), 1);
        assert_eq!(place(&rig), ViewerPlace::Call);
    }
    // In the call already: the system says it, as before.
    let mut rig = Rig::watching(Role::Member);
    rig.act(PlaybackIntent::MainWindowClosed);
    assert_eq!(rig.host.open_now(), 1);
}

/// F535: Escape leaves fullscreen, once: said twice, it does not go on to what
/// was behind.
#[test]
fn escape_leaves_fullscreen_only_once() {
    let mut rig = apart(Role::Member);
    go(&mut rig, ToggleFullscreen);
    for _ in 0..2 {
        rig.act(PlaybackIntent::Move(ExitFullscreen));
        assert_eq!(place(&rig), APART);
    }
    // From the call, back in the call, whatever was displayed behind.
    let mut rig = Rig::watching(Role::Member);
    go(&mut rig, ToggleFullscreen);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    for _ in 0..2 {
        go(&mut rig, ExitFullscreen);
        assert_eq!(place(&rig), ViewerPlace::Call);
        assert!(watch_of(&rig.harness.view()).is_some(), "the call is shown");
    }
}

/// The green button of macOS leaves fullscreen as Escape does.
#[test]
fn a_fullscreen_left_by_the_system_is_left() {
    let mut rig = apart(Role::Member);
    go(&mut rig, ToggleFullscreen);
    let full = |fullscreen| WindowLook {
        seen: WindowSeen::Visible,
        fullscreen,
        overlapped: false,
    };
    looks(&mut rig, WindowOf::PlayerFullscreen, full(true));
    assert_eq!(place(&rig), FULL_APART);
    looks(&mut rig, WindowOf::PlayerFullscreen, full(false));
    assert_eq!(place(&rig), APART);
}

/// What was behind a fullscreen is seen again as soon as it is left.
#[test]
fn the_window_behind_a_fullscreen_does_not_wait() {
    let mut rig = apart(Role::Member);
    go(&mut rig, ToggleFullscreen);
    let covered = WindowLook {
        seen: WindowSeen::Covered,
        fullscreen: false,
        overlapped: true,
    };
    looks(&mut rig, WindowOf::PlayerSeparate, covered);
    go(&mut rig, ExitFullscreen);
    assert_eq!(rig.host.open_now(), 1);
}

/// Under a question of the main window, the windows of the video still answer;
/// the screen behind the question does not change.
#[test]
fn a_question_in_the_main_window_does_not_stop_them() {
    let mut rig = apart(Role::Member);
    rig.intent(Intent::OpenHome);
    modal(Modal::ConfirmRemoval(A))(&mut rig);
    rig.act(PlaybackIntent::Move(ToggleFullscreen));
    assert_eq!(place(&rig), FULL_APART);
    rig.act(PlaybackIntent::Move(ExitFullscreen));
    rig.act(PlaybackIntent::Move(BringBack));
    assert_eq!(place(&rig), ViewerPlace::Call);
    assert_eq!(watch_of(&rig.harness.view()), None, "still the home");
    let mut rig = apart(Role::Member);
    modal(Modal::ConfirmRemoval(A))(&mut rig);
    rig.act(PlaybackIntent::Stop);
    nothing_left(&mut rig, "stopped under a question");
    // Nor do they close a menu there.
    let mut rig = apart(Role::Member);
    rig.intent(Intent::ToggleServerMenu);
    go(&mut rig, ToggleFullscreen);
    rig.act(PlaybackIntent::Rejoin);
    assert_eq!(rig.harness.model.server_menu, Some(A));
}
