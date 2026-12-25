//! Share that comes back to the call view (F154, F185), without a network:
//! "Bring back" (reminder, separate window, closing by the system) and the
//! exit from fullscreen started from the call view bring it back on screen,
//! wherever one is, except under a blocking window; a server
//! refusal after "Watch" leaves the call view with its avatars.

use disvoice_protocol::{ErrorCode, Role};

use super::call::{call, chat_channel};
use super::share::{A, share_commands};
use super::share_watch::{only_viewer, share, two_shares, watch, watch_answer};
use super::{BOB, DISCUSSION, Harness, channel};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, VideoIntent};
use crate::app::model::share_viewer::ViewerPlace;
use crate::app::view::{MainView, ShareStage};
use crate::media::VideoId;
use crate::servers::{RequestError, ServerId};

/// Action on Bob's share.
fn bob(action: fn(VideoId) -> VideoIntent) -> Intent {
    Intent::Video(action(share(BOB)))
}

/// Server A's call view is on screen, the image of Bob's share
/// in the centre.
fn call_view_with_the_picture(harness: &Harness) {
    assert_eq!(harness.model.selected(), Some(A));
    let shown = call(harness).expect("call view");
    assert_eq!(
        shown.share.map(|share| share.stage),
        Some(ShareStage::Video)
    );
    assert!(harness.view().video_in_call().is_some());
    assert_eq!(only_viewer(harness).video, share(BOB));
}

/// Bob watched in his separate window.
fn in_window() -> Harness {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(bob(VideoIntent::OpenWindow));
    harness
}

/// F154, F185: "Bring back" from the home.
#[test]
fn bringing_back_from_home_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::OpenHome);
    assert!(matches!(harness.view().main, MainView::Home(_)));
    harness.intent(bob(VideoIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// F154, F185: "Bring back" from a chat of the same server.
#[test]
fn bringing_back_from_a_chat_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(bob(VideoIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// F154, F185 : « Ramener » depuis un autre serveur.
#[test]
fn bringing_back_from_another_server_shows_the_call_view() {
    let mut harness = in_window();
    harness.connect_in_background(2, "Beta", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
    harness.intent(bob(VideoIntent::BringBack));
    call_view_with_the_picture(&harness);
}

/// Separate window closed by the system (same intent as "Bring back")
/// while a chat is displayed: the call view comes back.
#[test]
fn the_system_closing_the_window_shows_the_call_view() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = harness.intent(bob(VideoIntent::BringBack));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    call_view_with_the_picture(&harness);
}

/// Under a blocking window, the screen does not change, as for "Back
/// to the call": the share goes back to its place, the call bar says so;
/// the window closed, the call bar brings back the call view.
#[test]
fn under_a_blocking_window_the_screen_stays() {
    let mut harness = in_window();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::RemoveServer(A));
    assert!(!harness.model.accepts(&Intent::OpenCall));
    harness.intent(bob(VideoIntent::BringBack));
    assert_eq!(only_viewer(&harness).place, ViewerPlace::Call);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(Intent::Cancel);
    let bar = harness.view().call.expect("call bar");
    assert!(bar.watching.is_some());
    harness.intent(Intent::OpenCall);
    call_view_with_the_picture(&harness);
}

/// Esc from fullscreen started from the call view, the main window
/// having gone to a chat in the meantime: the call view comes back.
#[test]
fn leaving_the_fullscreen_shows_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(bob(VideoIntent::ToggleFullscreen));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    harness.intent(bob(VideoIntent::ExitFullscreen));
    call_view_with_the_picture(&harness);
}

/// "Watch" from a chat, then server refusal: the call view
/// stays, with its avatars large (no empty place) and the error
/// banner.
#[test]
fn a_refused_watch_leaves_the_call_view_with_its_avatars() {
    let mut harness = two_shares();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.intent(Intent::Video(VideoIntent::Watch(share(BOB))));
    assert!(call(&harness).is_some());
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, &[BOB], refused);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let shown = call(&harness).expect("call view");
    assert_eq!(shown.share, None);
    assert!(!shown.participants.is_empty());
    let view = harness.view();
    assert!(view.share.viewers.is_empty());
    assert!(!view.video_in_call().is_some());
    assert!(view.notice.is_some());
    assert_eq!(view.call.expect("call bar").watching, None);
}
