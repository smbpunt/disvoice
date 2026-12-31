//! A music and a video at once in a channel (F521, D31): what happens to one
//! changes nothing of the other. The server says one then the other: its
//! messages are made here.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    PlaybackAction, PlaybackDuration, PlaybackMedia, PlaybackRequest, PlaybackState,
};

use super::super::{DISCUSSION, slide};
use super::card::{card, open};
use super::commands::queued;
use super::windows::{apart, go, page, place};
use super::*;
use crate::app::intent::{MusicCardIntent, PlaybackOrder, SharedSlider, Slider, Step};
use crate::app::model::share_viewer::ViewerMove;
use crate::app::view::{CallView, CenterView, PlaybackBannerView, PlayingKind, SideView};

const MUSIC: PlaybackMedia = PlaybackMedia::Music;
const VIDEO: PlaybackMedia = PlaybackMedia::Video;

fn call(rig: &Rig) -> CallView {
    match rig.harness.server_view().center {
        CenterView::Call(call) => *call,
        other => panic!("the call expected, got {other:?}"),
    }
}

/// The bar of the video, in the call.
fn bar(rig: &Rig) -> PlaybackBannerView {
    call(rig).video.expect("the bar of the video")
}

/// What "Next" sends for the music, then for the video.
fn nexts(rig: &Rig) -> [Intent; 2] {
    let music = card(rig).controls.expect("the music is mine").next.1;
    [music, bar(rig).controls.expect("the video is mine").next.1]
}

/// Where the bar of each is.
fn places(rig: &Rig) -> [u16; 2] {
    let progress = [card(rig).progress, bar(rig).progress];
    progress.map(|progress| progress.expect("a length").slider.permille)
}

/// Item `id` of `media`, 200 s long, at 60 s.
fn plays(rig: &mut Rig, id: u64, media: PlaybackMedia, state: PlaybackState) {
    let mut long = item(id, media, BOB);
    long.entry.duration_ms = PlaybackDuration::new(200_000).ok();
    rig.changed(Some(current(long, state, 60)));
}

/// Music 7, whose card is open, and video 8 play; I am an admin, in the call.
fn both() -> Rig {
    let mut rig = Rig::new(Role::Admin);
    plays(&mut rig, 7, MUSIC, PlaybackState::Playing);
    plays(&mut rig, 8, VIDEO, PlaybackState::Playing);
    open(&mut rig);
    rig
}

fn acted(id: u64, action: PlaybackAction) -> PlaybackRequest {
    PlaybackRequest::ControlPlayback {
        entry_id: entry_id(id),
        action,
    }
}

/// F521, F530, F535: launched, paused, skipped or over, a music changes
/// nothing of the player: neither closed, nor opened again, nor told anything,
/// wherever it is.
#[test]
fn a_music_never_touches_the_player() {
    type Reach = fn() -> Rig;
    let places: [(&str, Reach); 3] = [
        ("call", || Rig::watching(Role::Member)),
        ("apart", || apart(Role::Member)),
        ("fullscreen", || {
            let mut rig = apart(Role::Member);
            go(&mut rig, ViewerMove::ToggleFullscreen);
            rig.act(PlaybackIntent::Room(
                PlayerWindow::Fullscreen,
                PlayerRoom::Enough,
            ));
            rig
        }),
    ];
    for (name, reach) in places {
        let mut rig = reach();
        let before = (place(&rig), page(&rig).is_some(), rig.status());
        let host = (rig.host.opened(), rig.host.open_now());
        rig.sent.clear();
        rig.calls.clear();
        rig.music(9, PlaybackState::Loading);
        rig.music(9, PlaybackState::Playing);
        rig.music(9, PlaybackState::Paused);
        rig.music(10, PlaybackState::Playing);
        queued(&mut rig, &[item(11, MUSIC, BOB)]);
        queued(&mut rig, &[]);
        rig.told(ended(SALON, MUSIC));
        let after = (place(&rig), page(&rig).is_some(), rig.status());
        assert_eq!(after, before, "{name}");
        assert_eq!((rig.host.opened(), rig.host.open_now()), host, "{name}");
        assert!(rig.sent.is_empty() && rig.calls.is_empty(), "{name}");
    }
}

/// F530: the videos over, the player closes, even with a music that plays on;
/// it does not offer to watch the music.
#[test]
fn the_end_of_the_videos_closes_the_player_during_a_music() {
    let mut rig = Rig::watching(Role::Member);
    rig.music(9, PlaybackState::Playing);
    rig.told(ended(SALON, VIDEO));
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    let shown = call(&rig);
    assert!(shown.music.is_some());
    assert_eq!((shown.video, shown.watch), (None, None));
}

/// F521: paused, passed or over, a video leaves the card of the music as it was,
/// and the music leaves the bar of the video.
#[test]
fn one_changes_and_the_other_stays() {
    type Shown = fn(&Rig) -> String;
    let cases: [(PlaybackMedia, PlaybackMedia, Shown); 2] = [
        (VIDEO, MUSIC, |rig| format!("{:?}", card(rig))),
        (MUSIC, VIDEO, |rig| format!("{:?}", bar(rig))),
    ];
    for (moving, stays, shown) in cases {
        let mut rig = both();
        let before = shown(&rig);
        plays(&mut rig, 20, moving, PlaybackState::Paused);
        assert_eq!(shown(&rig), before, "{moving:?} paused");
        plays(&mut rig, 21, moving, PlaybackState::Playing);
        assert_eq!(shown(&rig), before, "{moving:?} passed");
        rig.told(ended(SALON, moving));
        assert_eq!(shown(&rig), before, "{moving:?} over");
        let state = rig.harness.states.servers.get(&A).unwrap();
        assert!(state.playing(channel(SALON), stays).is_some());
        assert!(state.playing(channel(SALON), moving).is_none());
    }
}

/// F523: "Next" on the music then on the video are two presses, however close;
/// twice on the same one, only one.
#[test]
fn next_on_each_counts_twice() {
    let mut rig = both();
    for next in nexts(&rig) {
        rig.intent(next);
        advance(&mut rig.harness, Duration::from_millis(50));
    }
    let skips = [
        acted(7, PlaybackAction::Skip),
        acted(8, PlaybackAction::Skip),
    ];
    assert_eq!(rig.sent, skips);
    // The next video has just come under the pointer.
    plays(&mut rig, 9, VIDEO, PlaybackState::Playing);
    let [_, video] = nexts(&rig);
    rig.intent(video);
    assert_eq!(rig.sent, skips);
}

/// F523: each banner acts on its own item, from where it is.
#[test]
fn each_banner_acts_on_its_own() {
    let mut rig = Rig::new(Role::Admin);
    rig.changed(Some(current(
        item(7, MUSIC, BOB),
        PlaybackState::Playing,
        30,
    )));
    rig.changed(Some(current(
        item(8, VIDEO, BOB),
        PlaybackState::Paused,
        90,
    )));
    open(&mut rig);
    let music = card(&rig).controls.unwrap().toggle.intent;
    rig.intent(music.expect("nothing holds it back"));
    let video = bar(&rig).controls.unwrap().toggle.1;
    rig.intent(video);
    let at = |seconds: u64| PlaybackPosition::new(seconds * 1000).unwrap();
    let pause = PlaybackAction::Pause {
        position_ms: at(30),
    };
    let resume = PlaybackAction::Resume {
        position_ms: at(90),
    };
    assert_eq!(rig.sent, [acted(7, pause), acted(8, resume)]);
}

/// F528: a bar held is that of one banner, and its place goes to that item;
/// the other one passes without letting it go.
#[test]
fn the_bar_held_is_that_of_one_of_them() {
    let mut rig = both();
    let bar = |media| Slider::Shared(SharedSlider::Position(A, channel(SALON), media));
    rig.intent(slide(bar(MUSIC), 500));
    assert_eq!(places(&rig), [500, 300]);
    plays(&mut rig, 9, VIDEO, PlaybackState::Playing);
    rig.intent(Intent::ReleaseSlider(bar(VIDEO)));
    assert_eq!(rig.sent, []);
    rig.intent(Intent::ReleaseSlider(bar(MUSIC)));
    let position_ms = PlaybackPosition::new(100_000).unwrap();
    assert_eq!(rig.sent, [acted(7, PlaybackAction::Seek { position_ms })]);
}

/// F528: a place on its way for one is kept while the other one moves, and
/// several arrows go on adding up.
#[test]
fn a_place_on_its_way_does_not_forget_the_other() {
    let mut rig = both();
    let bar = |media| Slider::Shared(SharedSlider::Position(A, channel(SALON), media));
    for media in [VIDEO, MUSIC, VIDEO] {
        rig.intent(Intent::StepSlider(bar(media), Step::Up));
    }
    let to = |id, seconds: u64| {
        let position_ms = PlaybackPosition::new(seconds * 1000).unwrap();
        acted(id, PlaybackAction::Seek { position_ms })
    };
    assert_eq!(rig.sent, [to(8, 70), to(7, 70), to(8, 80)]);
}

/// F521, F532: while I watch in the call, the music takes no room there: its
/// queue has all of its card, and it is back among the avatars once I stop.
#[test]
fn the_music_takes_no_room_from_the_player() {
    let mut rig = Rig::watching(Role::Admin);
    rig.music(9, PlaybackState::Playing);
    let beside = |rig: &Rig| {
        let call = call(rig);
        assert!(call.video.is_some());
        call.row_music().is_some()
    };
    assert!(!beside(&rig));
    let open = PlaybackOrder::OpenQueue(MUSIC);
    rig.intent(Intent::PlaybackOrder(A, channel(SALON), open));
    let SideView::Queue(queue) = rig.harness.server_view().side else {
        panic!("a queue expected");
    };
    let top = queue.music.expect("the music at the top");
    assert!(top.controls.is_some() && top.volume.is_some());
    assert_eq!((top.queue, top.close, queue.banner), (None, None, None));
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    // Apart, the call has the room again.
    go(&mut rig, ViewerMove::OpenWindow);
    assert!(beside(&rig));
    go(&mut rig, ViewerMove::BringBack);
    rig.act(PlaybackIntent::Stop);
    assert!(beside(&rig));
}

/// F528, F535: the bar of the separate window moves, whatever the main window
/// shows.
#[test]
fn the_bar_of_the_separate_window_moves() {
    let mut rig = apart(Role::Admin);
    plays(&mut rig, 7, VIDEO, PlaybackState::Playing);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    rig.sent.clear();
    let bar = Slider::Shared(SharedSlider::Position(A, channel(SALON), VIDEO));
    rig.intent(slide(bar, 500));
    rig.intent(Intent::ReleaseSlider(bar));
    let position_ms = PlaybackPosition::new(100_000).unwrap();
    assert_eq!(rig.sent, [acted(7, PlaybackAction::Seek { position_ms })]);
}

/// F528: what moves first is drawn first, and a still one wakes nothing; nor
/// does the music without its card.
#[test]
fn both_are_drawn_when_they_move() {
    let mut rig = Rig::new(Role::Member);
    let due = |rig: &Rig| rig.harness.model.banner_moves_in(&rig.harness.states);
    plays(&mut rig, 7, MUSIC, PlaybackState::Playing);
    assert_eq!(due(&rig), None);
    open(&mut rig);
    advance(&mut rig.harness, Duration::from_millis(400));
    plays(&mut rig, 8, VIDEO, PlaybackState::Playing);
    assert_eq!(due(&rig), Some(Duration::from_millis(600)));
    plays(&mut rig, 7, MUSIC, PlaybackState::Paused);
    assert_eq!(due(&rig), Some(Duration::from_secs(1)));
    plays(&mut rig, 8, VIDEO, PlaybackState::Paused);
    assert_eq!(due(&rig), None);
}

/// F528: each queue is its own list, with its own numbers and its own banner;
/// opening one takes the place of the other.
#[test]
fn each_queue_has_its_numbers() {
    let mut rig = both();
    let waiting = [
        item(20, VIDEO, BOB),
        item(21, MUSIC, BOB),
        item(22, VIDEO, BOB),
    ];
    queued(&mut rig, &waiting);
    let counts = [card(&rig).queue, bar(&rig).queue].map(|queue| queue.unwrap().count);
    assert_eq!(counts.map(Option::unwrap), ["1", "2"]);
    rig.intent(Intent::MusicCard(MusicCardIntent::Close));
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    for (media, title, kind, numbers) in [
        (MUSIC, "File de la musique", PlayingKind::Music, &[1][..]),
        (VIDEO, "File des vidéos", PlayingKind::Video, &[1, 2]),
    ] {
        let open = PlaybackOrder::OpenQueue(media);
        rig.intent(Intent::PlaybackOrder(A, channel(SALON), open));
        let SideView::Queue(queue) = rig.harness.server_view().side else {
            panic!("a queue expected");
        };
        assert_eq!(queue.title, title);
        let shown: Vec<_> = queue.items.iter().map(|item| item.number).collect();
        assert_eq!(shown, numbers);
        let own = |item: &crate::app::view::QueueItemView| item.playing.kind == kind;
        assert!(queue.items.iter().all(own));
        let top = queue.music.map(|card| card.playing);
        let top = top.or(queue.banner.map(|banner| banner.playing));
        assert_eq!(top.unwrap().kind, kind);
    }
    // The music over, the queue of the videos stays open.
    rig.told(ended(SALON, MUSIC));
    let open = rig.harness.model.side.shown.queue();
    assert_eq!(open, Some(((A, channel(SALON)), VIDEO)));
}
