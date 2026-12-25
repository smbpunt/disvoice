//! Share watched in a separate window (F154), without a network: opening,
//! "Bring back", closing by the system, fullscreen from the window and
//! return by Esc, another share watched, end of watching in each case,
//! window place kept from one launch to the next.

use std::time::Duration;

use disvoice_protocol::{ServerMessage, ShareStopReason};

use super::call::call;
use super::share::{A, share_commands};
use super::share_watch::{CAROLE, only_viewer, share, two_shares, watch, watches_nothing};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::{Command, ShareCommand};
use crate::app::intent::{Intent, VideoIntent};
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::ShareStage;
use crate::app::viewer_window::{Screen, ScreenRect, WindowPlacement, viewer_window_placement};
use crate::media::VideoId;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, VoiceStatus};

/// Action on Bob's share.
fn bob(action: fn(VideoId) -> VideoIntent) -> Intent {
    Intent::Video(action(share(BOB)))
}

fn place(harness: &Harness) -> ViewerPlace {
    only_viewer(harness).place
}

/// What takes the place of the avatars in the call view (F185).
fn stage(harness: &Harness) -> Option<ShareStage> {
    call(harness)
        .expect("call view")
        .share
        .map(|share| share.stage)
}

/// Bob watched, in his separate window.
fn in_window() -> Harness {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert!(harness.intent(bob(VideoIntent::OpenWindow)).is_empty());
    harness
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> ScreenRect {
    ScreenRect::new(x, y, width, height).unwrap()
}

fn placement(screen: &str, bounds: ScreenRect) -> WindowPlacement {
    WindowPlacement {
        screen: screen.to_owned(),
        bounds,
    }
}

/// "Open in a window": the window takes the share, the call
/// view loses it (avatars large) and the main window shows the
/// reminder; nothing changes for the share chain.
#[test]
fn opening_the_window_moves_the_share_out_of_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert_eq!(place(&harness), ViewerPlace::Call);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    let commands = harness.intent(bob(VideoIntent::OpenWindow));
    assert!(share_commands(&commands).is_empty());
    assert_eq!(stage(&harness), None);
    assert!(!harness.view().video_in_call().is_some());
    let shown = only_viewer(&harness);
    assert_eq!(shown.place, ViewerPlace::Window);
    assert!(shown.place.window_open());
    assert_eq!(shown.window_title, "bob — partage d'écran");
    assert_eq!(
        shown.reminder.as_deref(),
        Some("Partage de bob ouvert dans une fenêtre")
    );
    assert_eq!(shown.window, None);
    assert!(!shown.window_button);
}

/// The reminder only lives with the window; it is part of the share's
/// view, whatever the main window's screen (offline server,
/// settings...).
#[test]
fn the_reminder_follows_the_window_only() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    assert_eq!(only_viewer(&harness).reminder, None);
    assert!(only_viewer(&harness).window_button);
    harness.intent(bob(VideoIntent::OpenWindow));
    harness.intent(Intent::OpenSettings);
    assert!(only_viewer(&harness).reminder.is_some());
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    assert!(only_viewer(&harness).reminder.is_some());
    harness.intent(bob(VideoIntent::BringBack));
    assert_eq!(only_viewer(&harness).reminder, None);
}

/// Nothing watched: no window.
#[test]
fn no_window_without_a_watched_share() {
    let mut harness = two_shares();
    harness.intent(bob(VideoIntent::OpenWindow));
    assert!(harness.view().share.viewers.is_empty());
    assert!(harness.model.share.watched.is_empty());
}

/// F185: "Bring back" puts the share back in the centre of the call view, in
/// place of the avatars, still watched; the reminder disappears.
#[test]
fn bringing_back_puts_the_share_in_the_call_view() {
    let mut harness = in_window();
    let commands = harness.intent(bob(VideoIntent::BringBack));
    assert!(share_commands(&commands).is_empty());
    let shown = only_viewer(&harness);
    assert_eq!((shown.place, shown.video), (ViewerPlace::Call, share(BOB)));
    assert_eq!(shown.reminder, None);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert!(harness.view().video_in_call().is_some());
}

/// Window closed by the system, even under a popup of the main
/// window: the share comes back in the call view, still watched,
/// without an image as long as the popup covers it.
#[test]
fn closing_the_window_by_the_system_brings_the_share_back() {
    let mut harness = in_window();
    harness.intent(Intent::RemoveServer(A));
    assert!(harness.view().modal.is_some());
    harness.intent(bob(VideoIntent::BringBack));
    let shown = only_viewer(&harness);
    assert_eq!((shown.place, shown.video), (ViewerPlace::Call, share(BOB)));
    assert_eq!(stage(&harness), Some(ShareStage::Covered));
    assert!(!harness.view().video_in_call().is_some());
    // The opening, though, starts from the main window: blocked.
    harness.intent(bob(VideoIntent::OpenWindow));
    assert_eq!(place(&harness), ViewerPlace::Call);
}

/// "Fullscreen" from the window; Esc (or the fullscreen window
/// closed) goes back to it. The window stays open behind.
#[test]
fn fullscreen_from_the_window_returns_to_it() {
    let mut harness = in_window();
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Window));
    assert!(full.window_open() && full.fullscreen());
    // The window's button leaves fullscreen: it says so.
    assert_eq!(
        only_viewer(&harness).fullscreen_button,
        "Quitter le plein écran"
    );
    harness.intent(bob(VideoIntent::ExitFullscreen));
    assert_eq!(only_viewer(&harness).fullscreen_button, "Plein écran");
    assert_eq!(place(&harness), ViewerPlace::Window);
    // The same button goes there and back.
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Window);
}

/// From the call view, fullscreen goes back to the call view; it
/// meanwhile keeps the "Shown fullscreen" reminder in place
/// of the image (F185).
#[test]
fn fullscreen_from_the_call_view_returns_to_it() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert_eq!(stage(&harness), Some(ShareStage::Fullscreen));
    assert!(!harness.view().video_in_call().is_some());
    // "Open in a window" is not offered in fullscreen.
    let shown = only_viewer(&harness);
    assert!(!shown.window_button);
    assert_eq!(shown.fullscreen_button, "Quitter le plein écran");
    harness.intent(bob(VideoIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Call);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// Window closed during fullscreen: Esc leads to the call view.
#[test]
fn a_window_closed_behind_the_fullscreen_leaves_the_call_view() {
    let mut harness = in_window();
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    harness.intent(bob(VideoIntent::BringBack));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert!(!full.window_open());
    harness.intent(bob(VideoIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Call);
}

/// F461: another share watched opens in the call view; the window keeps its
/// own.
#[test]
fn another_share_leaves_the_window_as_it_is() {
    let mut harness = in_window();
    watch(&mut harness, CAROLE);
    let viewers = harness.view().share.viewers;
    let places: Vec<_> = viewers
        .iter()
        .map(|viewer| (viewer.video, viewer.place))
        .collect();
    let expected = [
        (share(BOB), ViewerPlace::Window),
        (share(CAROLE), ViewerPlace::Call),
    ];
    assert_eq!(places, expected);
    assert_eq!(
        viewers[0].reminder.as_deref(),
        Some("Partage de bob ouvert dans une fenêtre")
    );
    assert_eq!(viewers[1].reminder, None);
    assert_eq!(harness.view().video_in_call(), Some(share(CAROLE)));
}

/// End of watching, window open (and fullscreen from the window):
/// nothing watched any more, the window closes, and a next watched
/// share opens in the call view.
fn ends_and_closes(end: impl Fn(&mut Harness) -> Vec<Command>) -> Vec<Vec<Command>> {
    let mut all = Vec::new();
    for fullscreen in [false, true] {
        let mut harness = in_window();
        if fullscreen {
            harness.intent(bob(VideoIntent::ToggleFullscreen));
        }
        all.push(end(&mut harness));
        assert!(harness.view().share.viewers.is_empty());
        assert!(harness.model.share.watched.is_empty());
    }
    all
}

/// "Stop watching", from the window.
#[test]
fn stopping_watching_closes_the_window() {
    for commands in ends_and_closes(|harness| harness.intent(bob(VideoIntent::StopWatching))) {
        assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
        assert!(watches_nothing(&commands));
    }
}

/// The watched share stops.
#[test]
fn the_share_ending_closes_the_window() {
    ends_and_closes(|harness| {
        let stopped = ServerMessage::ShareStopped {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: ShareStopReason::Stopped,
        };
        harness.message(A, stopped)
    });
}

/// Voice exit.
#[test]
fn leaving_voice_closes_the_window() {
    ends_and_closes(|harness| {
        harness.intent(Intent::LeaveVoice);
        harness.event(A, ServerEventKind::Voice(VoiceStatus::Left))
    });
}

/// Server disconnection.
#[test]
fn a_disconnection_closes_the_window() {
    ends_and_closes(|harness| {
        let cut = ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: Duration::from_secs(1),
            cause: RetryCause::Lost,
        };
        harness.event(A, ServerEventKind::Status(cut))
    });
}

/// After an end of watching, the next share opens in the call view.
#[test]
fn the_next_share_opens_in_the_call_view() {
    let mut harness = in_window();
    harness.intent(bob(VideoIntent::StopWatching));
    watch(&mut harness, CAROLE);
    assert_eq!(place(&harness), ViewerPlace::Call);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// Size and position: movements are retained without writing or a
/// new screen; the last place is written once, on closing
/// of the window, read back at the next launch, and taken up on opening if
/// the screen is still there.
#[test]
fn the_window_place_survives_a_restart() {
    let mut harness = in_window();
    let before = harness.view();
    for x in [2000, 2050, 2100] {
        let moved = placement("second", rect(x, 200, 1280, 720));
        assert!(
            harness
                .intent(Intent::PlaceViewerWindow(share(BOB), moved))
                .is_empty()
        );
    }
    assert_eq!(harness.view(), before);
    let moved = placement("second", rect(2100, 200, 1280, 720));
    let commands = harness.intent(bob(VideoIntent::BringBack));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    // Reopened then closed again without moving: nothing to rewrite.
    harness.intent(bob(VideoIntent::OpenWindow));
    assert!(harness.intent(bob(VideoIntent::BringBack)).is_empty());
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();

    let mut relaunched = two_shares();
    relaunched
        .model
        .loaded(AudioPrefs::load(dir.path()).unwrap(), None, String::new());
    watch(&mut relaunched, BOB);
    relaunched.intent(bob(VideoIntent::OpenWindow));
    let saved = only_viewer(&relaunched).window.expect("place kept");
    assert_eq!(saved, moved);
    let main = Screen {
        id: "principal".into(),
        bounds: rect(0, 0, 1920, 1080),
    };
    let second = Screen {
        id: "second".into(),
        bounds: rect(1920, 0, 2560, 1440),
    };
    let screens = [main.clone(), second];
    assert_eq!(
        viewer_window_placement(Some(&saved), &main, &screens),
        moved
    );
    // Screen unplugged since: centre of the main screen.
    assert_eq!(
        viewer_window_placement(Some(&saved), &main, std::slice::from_ref(&main)),
        placement("principal", rect(320, 180, 1280, 720))
    );
}

/// End of watching, window open: the last place is written too.
#[test]
fn the_window_place_is_kept_when_watching_ends() {
    let mut harness = in_window();
    let moved = placement("principal", rect(10, 10, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(share(BOB), moved.clone()));
    let commands = harness.intent(bob(VideoIntent::StopWatching));
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Command::SaveAudio(_)))
    );
    assert_eq!(harness.model.prefs.viewer_window, Some(moved));
}

/// The window that moves under a popup is retained too, without closing the
/// server menu.
#[test]
fn moving_the_window_passes_any_popup() {
    let mut harness = in_window();
    harness.intent(Intent::ToggleServerMenu);
    let moved = placement("principal", rect(10, 10, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(share(BOB), moved));
    assert_eq!(harness.model.server_menu, Some(A));
    harness.intent(Intent::RemoveServer(A));
    let other = placement("principal", rect(20, 20, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(share(BOB), other.clone()));
    let commands = harness.intent(bob(VideoIntent::BringBack));
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(harness.model.prefs.viewer_window, Some(other));
}
