//! Share watched in a separate window (F154), without a network: opening,
//! "Bring back", closing by the system, fullscreen from the window and
//! return by Esc, another share watched, end of watching in each case,
//! window place kept from one launch to the next.

use std::time::Duration;

use disvoice_protocol::{ServerMessage, ShareStopReason};

use super::call::call;
use super::share::{A, share_commands, share_request};
use super::share_watch::{CAROLE, two_shares, watch};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::{Command, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent};
use crate::app::model::share_viewer::{ViewerOrigin, ViewerPlace};
use crate::app::view::{ShareStage, ViewerView};
use crate::app::viewer_window::{Screen, ScreenRect, WindowPlacement, viewer_window_placement};
use crate::media::share::no_view;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, VoiceStatus};

fn share(intent: ShareIntent) -> Intent {
    Intent::Share(intent)
}

fn viewer(harness: &Harness) -> ViewerView {
    harness.view().share.viewer.expect("watched share")
}

fn place(harness: &Harness) -> ViewerPlace {
    viewer(harness).place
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
    assert!(harness.intent(share(ShareIntent::OpenWindow)).is_empty());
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
    let commands = harness.intent(share(ShareIntent::OpenWindow));
    assert!(share_commands(&commands).is_empty());
    assert_eq!(stage(&harness), None);
    assert!(!harness.view().share_in_call());
    let shown = viewer(&harness);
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
    assert_eq!(viewer(&harness).reminder, None);
    assert!(viewer(&harness).window_button);
    harness.intent(share(ShareIntent::OpenWindow));
    harness.intent(Intent::OpenSettings);
    assert!(viewer(&harness).reminder.is_some());
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert!(viewer(&harness).reminder.is_some());
    harness.intent(share(ShareIntent::BringBack));
    assert_eq!(viewer(&harness).reminder, None);
}

/// Nothing watched: no window.
#[test]
fn no_window_without_a_watched_share() {
    let mut harness = two_shares();
    harness.intent(share(ShareIntent::OpenWindow));
    assert!(harness.view().share.viewer.is_none());
    assert_eq!(harness.model.share.viewer, ViewerPlace::Call);
}

/// F185: "Bring back" puts the share back in the centre of the call view, in
/// place of the avatars, still watched; the reminder disappears.
#[test]
fn bringing_back_puts_the_share_in_the_call_view() {
    let mut harness = in_window();
    let commands = harness.intent(share(ShareIntent::BringBack));
    assert!(share_commands(&commands).is_empty());
    let shown = viewer(&harness);
    assert_eq!((shown.place, shown.sharer), (ViewerPlace::Call, user(BOB)));
    assert_eq!(shown.reminder, None);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert!(harness.view().share_in_call());
}

/// Window closed by the system, even under a popup of the main
/// window: the share comes back in the call view, still watched,
/// without an image as long as the popup covers it.
#[test]
fn closing_the_window_by_the_system_brings_the_share_back() {
    let mut harness = in_window();
    harness.intent(Intent::RemoveServer(A));
    assert!(harness.view().modal.is_some());
    harness.intent(share(ShareIntent::BringBack));
    let shown = viewer(&harness);
    assert_eq!((shown.place, shown.sharer), (ViewerPlace::Call, user(BOB)));
    assert_eq!(stage(&harness), Some(ShareStage::Covered));
    assert!(!harness.view().share_in_call());
    // The opening, though, starts from the main window: blocked.
    harness.intent(share(ShareIntent::OpenWindow));
    assert_eq!(place(&harness), ViewerPlace::Call);
}

/// "Fullscreen" from the window; Esc (or the fullscreen window
/// closed) goes back to it. The window stays open behind.
#[test]
fn fullscreen_from_the_window_returns_to_it() {
    let mut harness = in_window();
    harness.intent(share(ShareIntent::ToggleFullscreen));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Window));
    assert!(full.window_open() && full.fullscreen());
    // The window's button leaves fullscreen: it says so.
    assert_eq!(viewer(&harness).fullscreen_button, "Quitter le plein écran");
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(viewer(&harness).fullscreen_button, "Plein écran");
    assert_eq!(place(&harness), ViewerPlace::Window);
    // The same button goes there and back.
    harness.intent(share(ShareIntent::ToggleFullscreen));
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Window);
}

/// From the call view, fullscreen goes back to the call view; it
/// meanwhile keeps the "Shown fullscreen" reminder in place
/// of the image (F185).
#[test]
fn fullscreen_from_the_call_view_returns_to_it() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(share(ShareIntent::ToggleFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert_eq!(stage(&harness), Some(ShareStage::Fullscreen));
    assert!(!harness.view().share_in_call());
    // "Open in a window" is not offered in fullscreen.
    let shown = viewer(&harness);
    assert!(!shown.window_button);
    assert_eq!(shown.fullscreen_button, "Quitter le plein écran");
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Call);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// Window closed during fullscreen: Esc leads to the call view.
#[test]
fn a_window_closed_behind_the_fullscreen_leaves_the_call_view() {
    let mut harness = in_window();
    harness.intent(share(ShareIntent::ToggleFullscreen));
    harness.intent(share(ShareIntent::BringBack));
    let full = place(&harness);
    assert_eq!(full, ViewerPlace::Fullscreen(ViewerOrigin::Call));
    assert!(!full.window_open());
    harness.intent(share(ShareIntent::ExitFullscreen));
    assert_eq!(place(&harness), ViewerPlace::Call);
}

/// Watching another share replaces the video in the open window,
/// which stays open, title and reminder following.
#[test]
fn another_share_replaces_the_video_in_the_window() {
    let mut harness = in_window();
    watch(&mut harness, CAROLE);
    let shown = viewer(&harness);
    assert_eq!(
        (shown.place, shown.sharer),
        (ViewerPlace::Window, user(CAROLE))
    );
    assert_eq!(shown.window_title, "#3 — partage d'écran");
    assert_eq!(
        shown.reminder.as_deref(),
        Some("Partage de #3 ouvert dans une fenêtre")
    );
}

/// End of watching, window open (and fullscreen from the window):
/// nothing watched any more, the window closes, and a next watched
/// share opens in the call view.
fn ends_and_closes(end: impl Fn(&mut Harness) -> Vec<Command>) -> Vec<Vec<Command>> {
    let mut all = Vec::new();
    for fullscreen in [false, true] {
        let mut harness = in_window();
        if fullscreen {
            harness.intent(share(ShareIntent::ToggleFullscreen));
        }
        all.push(end(&mut harness));
        assert!(harness.view().share.viewer.is_none());
        assert_eq!(harness.model.share.viewer, ViewerPlace::Call);
    }
    all
}

/// "Stop watching", from the window.
#[test]
fn stopping_watching_closes_the_window() {
    for commands in ends_and_closes(|harness| harness.intent(share(ShareIntent::StopWatching))) {
        assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
        let unwatch = (no_view(), ShareRequest::Unwatch);
        assert_eq!(share_request(&commands), Some(unwatch));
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
    harness.intent(share(ShareIntent::StopWatching));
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
        assert!(harness.intent(Intent::PlaceViewerWindow(moved)).is_empty());
    }
    assert_eq!(harness.view(), before);
    let moved = placement("second", rect(2100, 200, 1280, 720));
    let commands = harness.intent(share(ShareIntent::BringBack));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    // Reopened then closed again without moving: nothing to rewrite.
    harness.intent(share(ShareIntent::OpenWindow));
    assert!(harness.intent(share(ShareIntent::BringBack)).is_empty());
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();

    let mut relaunched = two_shares();
    relaunched
        .model
        .loaded(AudioPrefs::load(dir.path()).unwrap(), None, String::new());
    watch(&mut relaunched, BOB);
    relaunched.intent(share(ShareIntent::OpenWindow));
    let saved = viewer(&relaunched).window.expect("place kept");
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
    harness.intent(Intent::PlaceViewerWindow(moved.clone()));
    let commands = harness.intent(share(ShareIntent::StopWatching));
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
    harness.intent(Intent::PlaceViewerWindow(moved));
    assert_eq!(harness.model.server_menu, Some(A));
    harness.intent(Intent::RemoveServer(A));
    let other = placement("principal", rect(20, 20, 800, 450));
    harness.intent(Intent::PlaceViewerWindow(other.clone()));
    let commands = harness.intent(share(ShareIntent::BringBack));
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
    assert_eq!(harness.model.prefs.viewer_window, Some(other));
}
