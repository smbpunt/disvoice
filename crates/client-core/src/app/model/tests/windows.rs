//! What is received follows the windows (F464 to F467), from what the system
//! says of each to what is asked of the server, without a network: the table
//! of the § 3 of the spec, two screens, the ways back to Disvoice, a
//! fullscreen left by the system. The voices never change.

use std::time::Duration;

use disvoice_protocol::{ViewAudio, ViewVersion};

use super::share::A;
use super::share_watch::{CAROLE, accept_lists, share};
use super::storage::advance;
use super::videos::{Asked, DAVE, FULL, LIGHT, OFF, ON, PAUSED, done, everything, wanted, webcam};
use super::{BOB, DISCUSSION, Harness, channel, open_card, webcams};
use crate::app::intent::{Field, Intent, VideoIntent};
use crate::app::model::AudioPlan;
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::window_follow::{WindowOf, WindowReports};
use crate::audio::HeardShares;
use crate::desktop::{ScreenSpaces, WindowFacts, WindowPresence, look};
use crate::media::VideoId;

use ScreenSpaces::{Separate, Shared};
use WindowOf::{Fullscreen, Main, Separate as Window};
use WindowPresence::{InSight, OutOfSight, Reduced};

const LEFT: u64 = 1;
const RIGHT: u64 = 2;

/// A window that is not in fullscreen, on the left screen.
fn normal(presence: WindowPresence) -> WindowFacts {
    WindowFacts {
        presence,
        fullscreen: false,
        screen: Some(LEFT),
        depth: None,
        area: None,
    }
}

fn full(presence: WindowPresence) -> WindowFacts {
    WindowFacts {
        fullscreen: true,
        ..normal(presence)
    }
}

fn on(screen: u64, facts: WindowFacts) -> WindowFacts {
    WindowFacts {
        screen: Some(screen),
        ..facts
    }
}

/// The windows as the interface follows them.
struct Desktop {
    harness: Harness,
    reports: WindowReports,
    voices: AudioPlan,
}

impl Desktop {
    /// Bob then Carole's shares watched, both heard, and Dave's webcam.
    fn new() -> Self {
        let mut harness = everything();
        harness.message(A, webcams::on(DAVE));
        for action in [
            VideoIntent::Watch(share(BOB)),
            VideoIntent::Watch(share(CAROLE)),
            VideoIntent::ToggleSound(share(CAROLE)),
            VideoIntent::Watch(webcam(DAVE)),
        ] {
            done(&mut harness, action);
        }
        let voices = voices(&harness);
        let reports = WindowReports::default();
        Self {
            harness,
            reports,
            voices,
        }
    }

    fn act(&mut self, action: VideoIntent) -> &mut Self {
        done(&mut self.harness, action);
        self
    }

    /// What the system says of every window, not followed yet.
    fn read(&mut self, windows: &[(WindowOf, WindowFacts)], spaces: ScreenSpaces) {
        let facts: Vec<_> = windows.iter().map(|(_, facts)| *facts).collect();
        let windows = windows.iter().map(|(window, _)| *window);
        let looks = windows.zip(look(&facts, spaces)).collect();
        for change in self.reports.changes(looks) {
            self.harness.intent(Intent::Video(change));
        }
    }

    fn wait(&mut self, millis: u64) {
        advance(&mut self.harness, Duration::from_millis(millis));
        self.harness.model.settle_videos(&self.harness.states);
        accept_lists(&mut self.harness);
        assert_eq!(voices(&self.harness), self.voices, "voices unchanged");
    }

    /// Same as [`Self::read`], once it lasted.
    fn shows(&mut self, windows: &[(WindowOf, WindowFacts)]) -> Asked {
        self.shows_in(windows, Separate)
    }

    fn shows_in(&mut self, windows: &[(WindowOf, WindowFacts)], spaces: ScreenSpaces) -> Asked {
        self.read(windows, spaces);
        self.wait(300);
        wanted(&self.harness)
    }

    fn place(&self, video: VideoId) -> ViewerPlace {
        let watched = self.harness.model.share.watched.get(video);
        watched.expect("watched").place
    }
}

/// What the audio chain is given, without the shares.
fn voices(harness: &Harness) -> AudioPlan {
    let plan = harness.model.audio_plan(&harness.states);
    AudioPlan {
        shares: HeardShares::default(),
        ..plan.expect("in voice")
    }
}

fn bob() -> VideoId {
    share(BOB)
}

/// Bob, Carole, Dave's webcam: this version and sound for each.
fn asked(
    bob: (ViewVersion, ViewAudio),
    carole: (ViewVersion, ViewAudio),
    cam: ViewVersion,
) -> Asked {
    vec![
        (share(BOB), bob.0, bob.1),
        (share(CAROLE), carole.0, carole.1),
        (webcam(DAVE), cam, OFF),
    ]
}

/// Table of the spec, line 1: a share large in the call, without fullscreen:
/// the others small, live, with the sound chosen.
#[test]
fn large_in_the_call_cuts_nothing() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::ToggleLarge(bob()));
    let shown = desktop.shows(&[(Main, normal(InSight))]);
    assert_eq!(shown, asked((FULL, ON), (LIGHT, ON), LIGHT));
}

/// Line 2: a share in its window, Disvoice in sight beside it: the others go
/// on live, with the sound chosen.
#[test]
fn a_window_beside_disvoice_cuts_nothing() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::OpenWindow(bob()));
    let windows = [(Main, normal(InSight)), (Window(bob()), normal(InSight))];
    let shown = desktop.shows(&windows);
    assert_eq!(shown, asked((FULL, ON), (FULL, ON), LIGHT));
}

/// Line 3 (F465, F466): a fullscreen hides Disvoice: the others are no longer
/// received, silent; on leaving it all resumes at once, with the sound of
/// before. A webcam in fullscreen does the same.
#[test]
fn a_fullscreen_over_disvoice_cuts_the_others_until_it_closes() {
    for origin in [ViewerOrigin::Call, ViewerOrigin::Window] {
        let mut desktop = Desktop::new();
        if origin == ViewerOrigin::Window {
            desktop.act(VideoIntent::OpenWindow(bob()));
        }
        desktop.shows(&[(Main, normal(InSight))]);
        let before = wanted(&desktop.harness);
        desktop.act(VideoIntent::ToggleFullscreen(bob()));
        let mut windows = vec![
            (Main, normal(OutOfSight)),
            (Fullscreen(bob()), full(InSight)),
        ];
        if origin == ViewerOrigin::Window {
            windows.push((Window(bob()), normal(OutOfSight)));
        }
        let shown = desktop.shows(&windows);
        assert_eq!(shown, asked((FULL, ON), (PAUSED, OFF), PAUSED));
        // No moment where the one that was in fullscreen is cut. The windows
        // are not read again yet.
        desktop.act(VideoIntent::ExitFullscreen(bob()));
        let shown = wanted(&desktop.harness);
        assert_eq!(shown[0], before[0]);
        windows.retain(|(window, _)| *window != Fullscreen(bob()));
        for (_, facts) in &mut windows {
            facts.presence = InSight;
        }
        assert_eq!(desktop.shows(&windows), before, "{origin:?}");
    }
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::ToggleFullscreen(webcam(DAVE)));
    let shown = desktop.shows(&[
        (Main, normal(OutOfSight)),
        (Fullscreen(webcam(DAVE)), full(InSight)),
    ]);
    assert_eq!(shown, asked((PAUSED, OFF), (PAUSED, OFF), FULL));
}

/// Line 4 (F464, F465): the fullscreen is on another screen: Disvoice goes on,
/// live, with the sound chosen, even behind another application. Not if the
/// screens share their spaces (macOS): the fullscreen takes them all.
#[test]
fn a_fullscreen_on_another_screen_cuts_nothing() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::ToggleFullscreen(bob()));
    let fullscreen = (Fullscreen(bob()), on(RIGHT, full(InSight)));
    let live = asked((FULL, ON), (LIGHT, ON), LIGHT);
    for main in [InSight, OutOfSight] {
        let windows = [(Main, normal(main)), fullscreen];
        assert_eq!(desktop.shows(&windows), live, "{main:?}");
    }
    let windows = [(Main, normal(OutOfSight)), fullscreen];
    let shown = desktop.shows_in(&windows, Shared);
    assert_eq!(shown, asked((FULL, ON), (PAUSED, OFF), PAUSED));
}

/// F464: two fullscreens on two screens both go on, with their sound; what is
/// under one of them is cut.
#[test]
fn two_fullscreens_on_two_screens() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::ToggleFullscreen(bob()));
    desktop.act(VideoIntent::ToggleFullscreen(share(CAROLE)));
    let shown = desktop.shows(&[
        (Main, normal(OutOfSight)),
        (Fullscreen(bob()), full(InSight)),
        (Fullscreen(share(CAROLE)), on(RIGHT, full(InSight))),
    ]);
    assert_eq!(shown, asked((FULL, ON), (FULL, ON), PAUSED));
    // Moved to the same screen: the one in front hides the other.
    let shown = desktop.shows(&[
        (Main, normal(OutOfSight)),
        (Fullscreen(bob()), full(OutOfSight)),
        (Fullscreen(share(CAROLE)), full(InSight)),
    ]);
    assert_eq!(shown, asked((PAUSED, OFF), (FULL, ON), PAUSED));
}

/// F465: back to Disvoice without leaving the fullscreen, by another space
/// (macOS) or Alt+Tab (Windows): its videos resume; then cut again.
#[test]
fn back_to_disvoice_without_leaving_the_fullscreen() {
    let stacked = |depth, facts| WindowFacts {
        depth: Some(depth),
        ..facts
    };
    let macos = |main, over| [normal(main), full(over)];
    let windows = |main, over| [stacked(main, normal(InSight)), stacked(over, full(InSight))];
    let systems = [
        (macos(OutOfSight, InSight), macos(InSight, OutOfSight)),
        (windows(1, 0), windows(0, 1)),
    ];
    for (over, back) in systems {
        let mut desktop = Desktop::new();
        desktop.act(VideoIntent::ToggleFullscreen(bob()));
        let shows = |[main, full]: [WindowFacts; 2]| [(Main, main), (Fullscreen(bob()), full)];
        let cut = asked((FULL, ON), (PAUSED, OFF), PAUSED);
        assert_eq!(desktop.shows(&shows(over)), cut);
        let live = asked((FULL, ON), (LIGHT, ON), LIGHT);
        assert_eq!(desktop.shows(&shows(back)), live);
        assert!(desktop.place(bob()).fullscreen());
        assert_eq!(desktop.shows(&shows(over)), cut);
    }
}

/// F465: another application over Disvoice cuts nothing, without a
/// fullscreen, then with one left open in another space.
#[test]
fn another_application_over_disvoice_cuts_nothing() {
    let mut desktop = Desktop::new();
    let live = asked((LIGHT, ON), (LIGHT, ON), LIGHT);
    assert_eq!(desktop.shows(&[(Main, normal(OutOfSight))]), live);
    desktop.act(VideoIntent::ToggleFullscreen(bob()));
    let shown = desktop.shows(&[
        (Main, normal(OutOfSight)),
        (Fullscreen(bob()), full(OutOfSight)),
    ]);
    assert_eq!(shown, asked((FULL, ON), (LIGHT, ON), LIGHT));
}

/// F465: the main window put in fullscreen by the system covers a separate
/// window too; a separate window put in fullscreen by the system covers the
/// main one.
#[test]
fn a_fullscreen_of_the_system_counts() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::OpenWindow(bob()));
    let window = Window(bob());
    let shown = desktop.shows(&[(Main, full(InSight)), (window, normal(OutOfSight))]);
    assert_eq!(shown, asked((PAUSED, OFF), (FULL, ON), LIGHT));
    let shown = desktop.shows(&[(Main, normal(OutOfSight)), (window, full(InSight))]);
    assert_eq!(shown, asked((FULL, ON), (PAUSED, OFF), PAUSED));
    assert_eq!(desktop.place(bob()), ViewerPlace::Window);
}

/// F464: a fullscreen left by the button of the system goes back to where it
/// came from, as with Escape; opening, which starts as a normal window, does
/// not count, nor does a blocking window in the main one.
#[test]
fn a_fullscreen_left_by_the_system_goes_back() {
    let origins = [
        (ViewerOrigin::Call, ViewerPlace::Call),
        (ViewerOrigin::Window, ViewerPlace::Window),
    ];
    for (origin, back) in origins {
        let mut desktop = Desktop::new();
        if origin == ViewerOrigin::Window {
            desktop.act(VideoIntent::OpenWindow(bob()));
        }
        desktop.act(VideoIntent::ToggleFullscreen(bob()));
        let window = Fullscreen(bob());
        desktop.shows(&[(Main, normal(InSight)), (window, normal(InSight))]);
        assert_eq!(desktop.place(bob()), ViewerPlace::Fullscreen(origin));
        desktop.shows(&[(Main, normal(OutOfSight)), (window, full(InSight))]);
        desktop.harness.intent(Intent::RemoveServer(A));
        let left = [(Main, normal(InSight)), (window, normal(InSight))];
        desktop.read(&left, Separate);
        desktop.wait(299);
        assert_eq!(desktop.place(bob()), ViewerPlace::Fullscreen(origin));
        desktop.wait(1);
        assert_eq!(desktop.place(bob()), back);
        assert_eq!(wanted(&desktop.harness)[1].2, ON, "{origin:?}");
    }
}

/// The same, from the chat of another room: the call comes back on screen and
/// the draft stays in its room, as with Escape.
#[test]
fn a_fullscreen_left_by_the_system_moves_no_draft() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::ToggleFullscreen(bob()));
    let window = Fullscreen(bob());
    desktop.shows(&[(Main, normal(OutOfSight)), (window, full(InSight))]);
    let room = Intent::SelectChannel(channel(DISCUSSION));
    desktop.harness.intent(room.clone());
    let typed = Intent::Edit(Field::Composer, "for this room".into());
    desktop.harness.intent(typed);
    desktop.shows(&[(Main, normal(InSight)), (window, normal(InSight))]);
    assert_eq!(desktop.place(bob()), ViewerPlace::Call);
    let model = &desktop.harness.model;
    assert_ne!(model.current(), Some((A, channel(DISCUSSION))));
    assert_eq!(model.composer.draft().text(), "");
    desktop.harness.intent(room);
    let model = &desktop.harness.model;
    assert_eq!(model.composer.draft().text(), "for this room");
}

/// F467: a window minimized or hidden: its shares in light with their sound,
/// its webcams no longer; a separate one, for its video alone. All comes back
/// with the window.
#[test]
fn a_reduced_window_keeps_its_shares_in_light() {
    let mut desktop = Desktop::new();
    desktop.act(VideoIntent::OpenWindow(bob()));
    let live = asked((FULL, ON), (FULL, ON), LIGHT);
    let window = Window(bob());
    let mut shows = |main, own| desktop.shows(&[(Main, normal(main)), (window, normal(own))]);
    assert_eq!(shows(InSight, InSight), live);
    let main_reduced = asked((FULL, ON), (LIGHT, ON), PAUSED);
    assert_eq!(shows(Reduced, InSight), main_reduced);
    let own_reduced = asked((LIGHT, ON), (FULL, ON), LIGHT);
    assert_eq!(shows(InSight, Reduced), own_reduced);
    assert_eq!(shows(InSight, InSight), live);
    desktop.act(VideoIntent::OpenWindow(webcam(DAVE)));
    let own = (Window(webcam(DAVE)), normal(Reduced));
    let shown = desktop.shows(&[(Main, normal(InSight)), (window, normal(InSight)), own]);
    assert_eq!(shown, asked((FULL, ON), (FULL, ON), PAUSED));
}

/// The state of the windows is a report, not a gesture: it closes nothing,
/// goes through what is open, and changes nothing by itself; a window that
/// comes and goes changes nothing at all.
#[test]
fn a_report_is_not_a_gesture() {
    let mut desktop = Desktop::new();
    desktop.harness.intent(Intent::ToggleServerMenu);
    let before = wanted(&desktop.harness);
    desktop.read(&[(Main, normal(Reduced))], Separate);
    assert_eq!(desktop.harness.model.server_menu, Some(A));
    assert_eq!(wanted(&desktop.harness), before);
    desktop.read(&[(Main, normal(InSight))], Separate);
    desktop.wait(300);
    assert_eq!(wanted(&desktop.harness), before);
    desktop.harness.intent(open_card(BOB));
    let shown = desktop.shows(&[(Main, normal(Reduced))]);
    assert_eq!(shown, asked((LIGHT, ON), (LIGHT, ON), PAUSED));
}
