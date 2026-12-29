//! The bar of the fullscreen (F528), from the mouse to the screen.

use super::super::slide;
use super::windows::{go, page};
use super::*;
use crate::app::intent::{SharedSlider, Slider};
use crate::app::model::share_viewer::ViewerMove::{ExitFullscreen, OpenWindow, ToggleFullscreen};
use crate::app::playback::BarShown::{self, Hidden, Shown};
use crate::player::{PointerOver, PointerReport, PointerStep};

fn bar(rig: &Rig) -> BarShown {
    page(rig).expect("a window of the player").bar
}

pub(super) fn moves(rig: &mut Rig, over: PointerOver) {
    let step = PointerStep::Moved;
    rig.act(PlaybackIntent::Pointer(PointerReport { step, over }));
}

/// In fullscreen, playing with the others, nothing wrong.
pub(super) fn fullscreen(role: Role) -> Rig {
    let mut rig = Rig::watching(role);
    go(&mut rig, ToggleFullscreen);
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    moves(&mut rig, PointerOver::Elsewhere);
    rig
}

/// F528: it leaves by itself, whatever the player does meanwhile, and a move or
/// a key brings it back.
#[test]
fn it_leaves_after_three_seconds_and_comes_back() {
    let mut rig = fullscreen(Role::Member);
    rig.run(2);
    assert_eq!(bar(&rig), Shown);
    rig.run(1);
    assert_eq!(bar(&rig), Hidden);
    moves(&mut rig, PointerOver::Elsewhere);
    assert_eq!(bar(&rig), Shown);
    rig.run(3);
    assert_eq!(bar(&rig), Hidden);
    rig.act(PlaybackIntent::FullscreenKey);
    assert_eq!(bar(&rig), Shown);
    moves(&mut rig, PointerOver::Bar);
    rig.run(20);
    assert_eq!(bar(&rig), Shown, "under the mouse");
}

/// F528: the engine wakes up by itself to have it leave.
#[test]
fn the_engine_wakes_when_it_leaves() {
    let mut rig = fullscreen(Role::Member);
    let model = &mut rig.harness.model;
    // Paused for a minute, the page is still asked: only the bar is left.
    model.playback.watch.as_mut().unwrap().player = None;
    assert_eq!(model.playback_due_in(), Some(Duration::from_secs(3)));
    advance(&mut rig.harness, Duration::from_secs(3));
    assert_eq!(rig.harness.model.playback_due_in(), None);
}

/// F528: only in fullscreen, and seen first at each one.
#[test]
fn it_stays_in_the_window_and_is_seen_first_in_fullscreen() {
    let mut rig = Rig::watching(Role::Member);
    go(&mut rig, OpenWindow);
    rig.run(20);
    assert_eq!(bar(&rig), Shown);
    go(&mut rig, ToggleFullscreen);
    rig.run(10);
    assert_eq!(bar(&rig), Hidden);
    go(&mut rig, ExitFullscreen);
    rig.run(10);
    assert_eq!(bar(&rig), Shown);
    go(&mut rig, ToggleFullscreen);
    assert_eq!(bar(&rig), Shown);
}

/// F528: dragged, it stays; released, three seconds more.
#[test]
fn it_stays_while_the_progress_is_dragged() {
    let mut rig = fullscreen(Role::Admin);
    let position = SharedSlider::Position(A, channel(SALON), PlaybackMedia::Video);
    let position = Slider::Shared(position);
    rig.intent(slide(position, 500));
    rig.run(20);
    assert_eq!(bar(&rig), Shown);
    rig.intent(Intent::ReleaseSlider(position));
    rig.run(2);
    assert_eq!(bar(&rig), Shown);
    rig.run(2);
    assert_eq!(bar(&rig), Hidden);
}

/// F528: something to read or to do brings it back, and keeps it.
#[test]
fn a_problem_brings_it_back() {
    let mut rig = fullscreen(Role::Member);
    rig.run(3);
    assert_eq!(bar(&rig), Hidden);
    rig.playing = false;
    rig.run(20);
    assert_eq!(rig.status(), Some(PlayerStatus::Alone));
    assert_eq!(bar(&rig), Shown);
    rig.act(PlaybackIntent::Rejoin);
    assert_eq!(bar(&rig), Shown);
    rig.run(3);
    assert_eq!(bar(&rig), Hidden);
}
