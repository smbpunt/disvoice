//! The banner of what plays and its mark in the call (F527, F528): what each
//! person sees of it, when it is drawn again, what its buttons and its sliders
//! send.

use std::time::Duration;

use disvoice_protocol::{
    ErrorCode, PlaybackAction, PlaybackDuration, PlaybackMedia, PlaybackRequest, PlaybackSpeed,
    PlaybackState, Role,
};

use super::super::alerts::notice;
use super::super::{DISCUSSION, slide};
use super::visibility::window;
use super::*;
use crate::app::command::Purpose;
use crate::app::intent::{PlaybackOrder, SharedSlider, Slider, Step};
use crate::app::view::{CenterView, PlaybackBannerView, PlayingKind, PlayingView};
use crate::desktop::WindowSeen;
use crate::servers::RequestError;

fn call(rig: &Rig) -> crate::app::view::CallView {
    match rig.harness.server_view().center {
        CenterView::Call(call) => *call,
        other => panic!("the call expected, got {other:?}"),
    }
}

fn is_video(banner: &PlaybackBannerView) -> bool {
    banner.playing.kind == PlayingKind::Video
}

/// That of the video.
fn banner(rig: &Rig) -> PlaybackBannerView {
    let banners = call(rig).banners;
    let mut videos = banners.into_iter().filter(is_video);
    videos.next().expect("a banner")
}

/// Item 7, of `requester`, 200 s long, at 60 s.
fn plays(rig: &mut Rig, requester: u64, state: PlaybackState) {
    let mut entry = item(7, PlaybackMedia::Video, requester);
    entry.entry.duration_ms = PlaybackDuration::new(200_000).ok();
    rig.changed(Some(current(entry, state, 60)));
}

fn order(rig: &mut Rig, order: PlaybackOrder) {
    rig.intent(Intent::PlaybackOrder(A, channel(SALON), order));
}

fn acted(action: PlaybackAction) -> PlaybackRequest {
    PlaybackRequest::ControlPlayback {
        entry_id: entry_id(7),
        action,
    }
}

fn seek(seconds: u64) -> PlaybackRequest {
    let position_ms = PlaybackPosition::new(seconds * 1000).unwrap();
    acted(PlaybackAction::Seek { position_ms })
}

/// When the engine wakes to draw a banner again.
fn moves_in(rig: &Rig) -> Option<Duration> {
    rig.harness.model.banner_moves_in(&rig.harness.states)
}

/// F527: shown beside the participants and in the list of the channels, and
/// not one of them.
#[test]
fn what_plays_is_shown_but_not_counted() {
    let mut rig = Rig::new(Role::Member);
    let item_of = |rig: &Rig| {
        let groups = rig.harness.server_view().groups;
        let mut channels = groups.into_iter().flat_map(|group| group.channels);
        channels.find(|shown| shown.id == channel(SALON)).unwrap()
    };
    let (people, count) = (call(&rig).participants, item_of(&rig).participants.len());
    assert_eq!((call(&rig).playing, call(&rig).banners), (vec![], vec![]));
    plays(&mut rig, BOB, PlaybackState::Playing);
    let shown = call(&rig).playing;
    let [playing] = shown.as_slice() else {
        panic!("the video alone expected, got {shown:?}");
    };
    assert_eq!(
        (playing.kind, playing.label.as_str()),
        (PlayingKind::Video, "Vidéo")
    );
    assert_eq!(playing.title, "Un titre");
    assert_eq!(item_of(&rig).playing, shown);
    assert_eq!(call(&rig).participants, people);
    assert_eq!(item_of(&rig).participants.len(), count);
    // Two lines with a music, neither of them counted.
    rig.music(8, PlaybackState::Playing);
    let labels = |shown: &[PlayingView]| -> Vec<_> {
        shown.iter().map(|playing| playing.label.clone()).collect()
    };
    assert_eq!(labels(&call(&rig).playing), ["Musique", "Vidéo"]);
    assert_eq!(item_of(&rig).playing, call(&rig).playing);
    assert_eq!(call(&rig).participants, people);
    assert_eq!(item_of(&rig).participants.len(), count);
    rig.changed(None);
    assert_eq!(
        (call(&rig).playing, item_of(&rig).playing),
        (vec![], vec![])
    );
}

/// F528: without the control, no button, and a bar that does not move.
#[test]
fn the_banner_shows_only_what_i_may_do() {
    let mut rig = Rig::new(Role::Member);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let shown = banner(&rig);
    assert_eq!(shown.requester, "Demandé par bob");
    assert_eq!(
        (shown.time.to_string(), shown.state),
        ("1:00 / 3:20".to_owned(), None)
    );
    let progress = shown.progress.unwrap();
    assert_eq!((progress.slider.permille, progress.movable), (300, false));
    assert_eq!(shown.controls, None);
    // F526: the volume of a video is that of the player of YouTube.
    assert!(shown.my_volume.is_none() && shown.queue.is_some());

    plays(&mut rig, ME, PlaybackState::Paused);
    let shown = banner(&rig);
    assert_eq!(shown.state.as_deref(), Some("En pause"));
    assert!(shown.progress.unwrap().movable);
    let controls = shown.controls.unwrap();
    assert!(controls.paused);
    let speeds = controls.speeds.iter().map(|speed| speed.label.as_str());
    let labels = ["\u{d7}1", "\u{d7}1,25", "\u{d7}1,5", "\u{d7}2"];
    assert_eq!(speeds.collect::<Vec<_>>(), labels);
    assert!(controls.speeds[0].chosen);
}

#[test]
fn the_buttons_act_on_the_item_shown() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, BOB, PlaybackState::Playing);
    advance(&mut rig.harness, Duration::from_secs(3));
    let position_ms = PlaybackPosition::new(63_000).unwrap();
    let speed = PlaybackSpeed::Double;
    let controls = banner(&rig).controls.unwrap();
    rig.intent(controls.toggle.1);
    order(&mut rig, PlaybackOrder::Resume(entry_id(7)));
    order(&mut rig, PlaybackOrder::SetSpeed(entry_id(7), speed));
    order(&mut rig, PlaybackOrder::Pause(entry_id(6)));
    let expected = [
        acted(PlaybackAction::Pause { position_ms }),
        acted(PlaybackAction::Resume { position_ms }),
        acted(PlaybackAction::SetSpeed { speed }),
    ];
    assert_eq!(rig.sent, expected);
}

/// F523: the second click of a double click falls on the next item: it stays.
#[test]
fn a_double_click_on_next_skips_one_item() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let next = banner(&rig).controls.unwrap().next.1;
    rig.intent(next);
    rig.play(8);
    advance(&mut rig.harness, Duration::from_millis(200));
    let next = banner(&rig).controls.unwrap().next.1;
    rig.intent(next.clone());
    assert_eq!(rig.sent, [acted(PlaybackAction::Skip)]);
    advance(&mut rig.harness, Duration::from_millis(400));
    rig.intent(next);
    assert_eq!(rig.sent.len(), 2, "a later click counts");
    order(
        &mut rig,
        PlaybackOrder::Remove(PlaybackMedia::Video, entry_id(9)),
    );
    assert_eq!(rig.sent.len(), 3, "another button is not a double click");
}

/// F528: held, the bar shows the place under the pointer; released, it is sent
/// once.
#[test]
fn the_bar_sends_its_position_when_released() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let bar = Slider::Shared(SharedSlider::Position(
        A,
        channel(SALON),
        PlaybackMedia::Video,
    ));
    for permille in [400, 450, 500] {
        rig.intent(slide(bar, permille));
    }
    assert_eq!(rig.sent, []);
    let shown = banner(&rig);
    assert_eq!(shown.time.to_string(), "1:40 / 3:20");
    assert_eq!(shown.progress.unwrap().slider.permille, 500);
    rig.intent(Intent::ReleaseSlider(bar));
    rig.intent(Intent::ReleaseSlider(bar));
    assert_eq!(rig.sent, [seek(100)]);
    assert_eq!(
        banner(&rig).time.to_string(),
        "1:40 / 3:20",
        "until the answer"
    );
    rig.sent.clear();
    rig.intent(Intent::StepSlider(bar, Step::Up));
    rig.intent(Intent::StepSlider(bar, Step::Down));
    // Each starts from where the one before it goes: 100 s, then the arrows.
    assert_eq!(rig.sent, [seek(110), seek(100)]);
}

/// The item changed under the pointer: its place is not sent to another one.
#[test]
fn a_position_held_dies_with_its_item() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let bar = Slider::Shared(SharedSlider::Position(
        A,
        channel(SALON),
        PlaybackMedia::Video,
    ));
    rig.intent(slide(bar, 500));
    let mut next = item(8, PlaybackMedia::Video, BOB);
    next.entry.duration_ms = PlaybackDuration::new(100_000).ok();
    rig.changed(Some(current(next, PlaybackState::Playing, 0)));
    assert_eq!(banner(&rig).time.to_string(), "0:00 / 1:40");
    // The drag goes on, over the bar of the next item.
    rig.intent(slide(bar, 800));
    assert_eq!(banner(&rig).time.to_string(), "0:00 / 1:40");
    rig.intent(Intent::ReleaseSlider(bar));
    assert_eq!(rig.sent, []);
    rig.intent(slide(bar, 800));
    rig.intent(Intent::ReleaseSlider(bar));
    assert_eq!(rig.sent.len(), 1, "a new drag counts");
}

/// The control lost under the pointer: the slider is no longer there to be
/// released, and shows what is true.
#[test]
fn a_slider_no_longer_mine_is_let_go() {
    let mut rig = Rig::new(Role::Member);
    plays(&mut rig, ME, PlaybackState::Playing);
    let bar = Slider::Shared(SharedSlider::Position(
        A,
        channel(SALON),
        PlaybackMedia::Video,
    ));
    rig.intent(slide(bar, 800));
    assert_eq!(banner(&rig).progress.unwrap().slider.permille, 800);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let progress = banner(&rig).progress.unwrap();
    assert_eq!((progress.movable, progress.slider.permille), (false, 300));
}

/// The answer to something else does not move the bar; refused, it goes back
/// to what is true.
#[test]
fn a_refused_position_goes_back() {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let bar = Slider::Shared(SharedSlider::Position(
        A,
        channel(SALON),
        PlaybackMedia::Video,
    ));
    let drawn = |rig: &Rig| banner(rig).progress.unwrap().slider.permille;
    rig.intent(slide(bar, 500));
    rig.intent(Intent::ReleaseSlider(bar));
    assert_eq!(rig.sent, [seek(100)]);
    let mut answered = |ticket, answer| {
        let purpose = Purpose::PlaybackOrder(ticket);
        let states = &rig.harness.states;
        let model = &mut rig.harness.model;
        model.request_answered(A, purpose, answer, states);
        drawn(&rig)
    };
    assert_eq!(answered(None, Ok(())), 500);
    let refusal = Err(RequestError::Rejected(ErrorCode::Forbidden));
    assert_eq!(answered(Some(1), refusal), 300);
    assert!(notice(&rig.harness).is_some());
}

/// F528: drawn once a second, whatever happens in between.
#[test]
fn the_banner_moves_once_a_second() {
    let mut rig = Rig::new(Role::Member);
    plays(&mut rig, BOB, PlaybackState::Playing);
    let first = banner(&rig);
    advance(&mut rig.harness, Duration::from_millis(400));
    assert_eq!(moves_in(&rig), Some(Duration::from_millis(600)));
    assert_eq!(banner(&rig), first);
    advance(&mut rig.harness, Duration::from_millis(600));
    assert_eq!(banner(&rig).time.to_string(), "1:01 / 3:20");
    assert_eq!(moves_in(&rig), Some(Duration::from_secs(1)));
}

/// F528: nothing wakes the engine while nothing advances, or while the banner
/// is not on screen.
#[test]
fn nothing_wakes_for_a_banner_still_or_out_of_sight() {
    let mut rig = Rig::new(Role::Admin);
    assert_eq!(moves_in(&rig), None, "nothing plays");
    for state in [
        PlaybackState::Waiting,
        PlaybackState::Loading,
        PlaybackState::Paused,
    ] {
        plays(&mut rig, BOB, state);
        assert_eq!(moves_in(&rig), None, "{state:?}");
    }
    plays(&mut rig, BOB, PlaybackState::Playing);
    let mut away = |what: &str, leave: fn(&mut Rig), back: fn(&mut Rig)| {
        assert!(moves_in(&rig).is_some(), "before: {what}");
        leave(&mut rig);
        assert_eq!(moves_in(&rig), None, "{what}");
        back(&mut rig);
        assert!(moves_in(&rig).is_some(), "after: {what}");
    };
    let call = |rig: &mut Rig| rig.intent(Intent::OpenCall);
    let chat = |rig: &mut Rig| rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    away("chat", chat, call);
    away("home", |rig| rig.intent(Intent::OpenHome), call);
    away(
        "settings",
        |rig| rig.intent(Intent::OpenSettings),
        |rig| rig.intent(Intent::Cancel),
    );
    away(
        "minimized",
        |rig| window(rig, WindowSeen::Reduced),
        |rig| window(rig, WindowSeen::Visible),
    );
    // The queue brings its own banner beside the chat.
    chat(&mut rig);
    order(&mut rig, PlaybackOrder::OpenQueue(PlaybackMedia::Video));
    assert!(moves_in(&rig).is_some());
}
