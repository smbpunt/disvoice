//! Where the card of the music opens (F527, X90), and when it closes: near the
//! click, or in the right column while a video is watched in the call, which
//! goes on (F533).

use crate::state::Role;
use disvoice_protocol::{PlaybackMedia, PlaybackState};

use super::super::DISCUSSION;
use super::card::{card, click, floating, in_column, open};
use super::leaving::cut;
use super::windows::{apart, go};
use super::*;
use crate::app::intent::{MusicCardIntent, PlaybackOrder};
use crate::app::model::share_viewer::ViewerMove;
use crate::app::view::{CenterView, MainView, SideView};
use crate::servers::{ConnectionStatus, ServerEventKind, StopReason};

fn close(rig: &mut Rig) {
    rig.intent(Intent::MusicCard(MusicCardIntent::Close));
}

fn places(rig: &Rig) -> (bool, bool) {
    (floating(rig).is_some(), in_column(rig).is_some())
}

const NEAR_THE_CLICK: (bool, bool) = (true, false);
const IN_THE_COLUMN: (bool, bool) = (false, true);
const CLOSED: (bool, bool) = (false, false);

/// Its cross, Escape and a click elsewhere close it, like that of a member.
#[test]
fn it_opens_near_the_click_and_closes() {
    let mut rig = Rig::new(Role::Member);
    open(&mut rig);
    assert_eq!(places(&rig), CLOSED, "nothing plays");
    rig.music(9, PlaybackState::Playing);
    let marked = |rig: &Rig| match rig.harness.server_view().center {
        CenterView::Call(call) => call.music.expect("the music").open,
        other => panic!("the call expected, got {other:?}"),
    };
    for leave in [
        Intent::MusicCard(MusicCardIntent::Close),
        Intent::Cancel,
        Intent::DismissOutside,
    ] {
        open(&mut rig);
        assert_eq!((places(&rig), marked(&rig)), (NEAR_THE_CLICK, true));
        rig.intent(leave.clone());
        assert_eq!((places(&rig), marked(&rig)), (CLOSED, false), "{leave:?}");
    }
}

/// F527: it closes when the music stops, not between two items; a video that
/// plays, waits or ends changes nothing of it.
#[test]
fn it_goes_with_the_music_and_not_with_a_video() {
    let mut rig = Rig::new(Role::Member);
    rig.music(9, PlaybackState::Playing);
    open(&mut rig);
    rig.play(7);
    rig.play(8);
    rig.told(ended(SALON, PlaybackMedia::Video));
    assert_eq!(places(&rig), NEAR_THE_CLICK);
    rig.music(10, PlaybackState::Loading);
    rig.music(10, PlaybackState::Playing);
    assert_eq!(places(&rig), NEAR_THE_CLICK, "the next item");
    rig.told(ended(SALON, PlaybackMedia::Music));
    assert_eq!(places(&rig), CLOSED);
    rig.music(11, PlaybackState::Playing);
    assert_eq!(places(&rig), CLOSED, "not opened again by itself");
}

/// F527, F533, X90: opened while I watch, it is in the right column: the player
/// is neither taken off nor paused, nothing is said to the server, and closing
/// it changes nothing either.
#[test]
fn while_watching_it_opens_beside_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.music(9, PlaybackState::Playing);
    let untouched = |rig: &Rig, when: &str| {
        assert_eq!(rig.status(), Some(PlayerStatus::Playing), "{when}");
        assert!(rig.playing && rig.host.open_now() == 1, "{when}");
        assert!(rig.sent.is_empty() && rig.calls.is_empty(), "{when}");
    };
    open(&mut rig);
    assert_eq!(places(&rig), IN_THE_COLUMN);
    untouched(&rig, "open");
    assert!(card(&rig).close.is_some());
    close(&mut rig);
    assert_eq!(places(&rig), CLOSED);
    untouched(&rig, "closed");
    open(&mut rig);
    rig.told(ended(SALON, PlaybackMedia::Music));
    assert_eq!(places(&rig), CLOSED);
    untouched(&rig, "the music over");
}

/// The video over, or watched no more, the card stays where it is; one that
/// floats goes to the column when the player comes under it.
#[test]
fn a_video_that_comes_or_goes_does_not_close_it() {
    let mut rig = Rig::watching(Role::Member);
    rig.music(9, PlaybackState::Playing);
    open(&mut rig);
    rig.told(ended(SALON, PlaybackMedia::Video));
    assert_eq!(places(&rig), IN_THE_COLUMN);
    open(&mut rig);
    assert_eq!(places(&rig), IN_THE_COLUMN, "never twice");

    let mut rig = apart(Role::Member);
    rig.music(9, PlaybackState::Playing);
    open(&mut rig);
    assert_eq!(places(&rig), NEAR_THE_CLICK, "the video is elsewhere");
    go(&mut rig, ViewerMove::BringBack);
    assert_eq!(places(&rig), IN_THE_COLUMN);
    assert_eq!(rig.harness.model.player_hidden(&rig.harness.states), None);
}

/// F527: "File" opens the queue of the music in the column, in the place of the
/// card, which it has at its top.
#[test]
fn its_queue_takes_its_place() {
    for watching in [false, true] {
        let mut rig = if watching {
            Rig::watching(Role::Member)
        } else {
            Rig::new(Role::Member)
        };
        rig.music(9, PlaybackState::Playing);
        open(&mut rig);
        let queue = card(&rig).queue.expect("\"File\"");
        assert!(!queue.open);
        rig.intent(queue.intent);
        assert_eq!(places(&rig), CLOSED);
        let SideView::Queue(shown) = rig.harness.server_view().side else {
            panic!("the queue expected");
        };
        assert_eq!(shown.title, "File de la musique");
        assert!(shown.music.is_some() && shown.banner.is_none());
    }
}

/// It opens for the server on screen only, and closes with it.
#[test]
fn it_stays_with_its_server() {
    let mut rig = Rig::watching(Role::Member);
    rig.music(9, PlaybackState::Playing);
    open(&mut rig);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(places(&rig), IN_THE_COLUMN, "beside the chat too");
    rig.intent(Intent::OpenHome);
    rig.intent(click(SALON));
    assert!(floating(&rig).is_none());
}

/// Cut from the server, it stays, even beside a queue fetched again; given up
/// by the server, nothing of it is left over the page that says so.
#[test]
fn it_outlives_a_cut_and_not_the_connection() {
    let mut rig = Rig::new(Role::Member);
    rig.music(9, PlaybackState::Playing);
    let queue = PlaybackOrder::OpenQueue(PlaybackMedia::Music);
    rig.intent(Intent::PlaybackOrder(A, channel(SALON), queue));
    open(&mut rig);
    rig.event(cut());
    rig.event(ServerEventKind::Synchronized);
    rig.event(ServerEventKind::Status(ConnectionStatus::Connected));
    assert_eq!(places(&rig), NEAR_THE_CLICK);
    let kicked = ConnectionStatus::Stopped(StopReason::Kicked);
    rig.event(ServerEventKind::Status(kicked));
    assert!(floating(&rig).is_none());
    let view = rig.harness.view();
    assert!(matches!(view.main, MainView::Offline(_)));
}

/// F528: near the click too, Tab reaches its buttons; under any other window it
/// reaches nothing of the page.
#[test]
fn the_keyboard_reaches_it() {
    let mut rig = Rig::new(Role::Member);
    rig.music(9, PlaybackState::Playing);
    let reached = |rig: &Rig| rig.harness.view().reached_by_tab();
    assert!(!reached(&rig), "no card, no bar");
    open(&mut rig);
    assert!(reached(&rig));

    let mut rig = Rig::watching(Role::Member);
    assert!(reached(&rig), "the bar of the video");
    rig.intent(Intent::OpenSettings);
    assert!(!reached(&rig));
}
