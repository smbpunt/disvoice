//! What the windows of the video show and offer (F532, F535): their buttons,
//! the reminder outside the call, the place kept, the banner that moves.

use super::super::DISCUSSION;
use super::visibility::{looks, window};
use super::watch::watch_of;
use super::windows::{APART, apart, go, page, place};
use super::*;
use crate::app::model::share_viewer::ViewerMove;
use crate::app::view::WatchView;
use crate::app::viewer_window::{ScreenRect, WindowPlacement};
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};
use crate::player::PlayerFault;
use ViewerMove::{BringBack, ExitFullscreen, OpenWindow, ToggleFullscreen};

/// F532, F535: each window offers what can be done from it.
#[test]
fn each_window_offers_its_own_moves() {
    let moves = |watch: &WatchView| -> Vec<_> { watch.moves.iter().map(|one| one.goes).collect() };
    let mut rig = Rig::watching(Role::Member);
    let call = watch_of(&rig.harness.view()).unwrap();
    assert_eq!(moves(&call), [OpenWindow, ToggleFullscreen]);
    let labels = call.moves.iter().map(|one| &*one.label);
    assert_eq!(labels.collect::<Vec<_>>(), ["Ouvrir à part", "Plein écran"]);

    go(&mut rig, OpenWindow);
    let shown = page(&rig).unwrap();
    assert_eq!(moves(&shown.watch), [ToggleFullscreen, BringBack]);
    assert_eq!(shown.title, "Un titre");
    assert_eq!(shown.banner.queue, None);
    let call = watch_of(&rig.harness.view()).unwrap();
    assert_eq!(call.place, None, "no room taken in the call");
    assert_eq!(call.note.as_deref(), Some("La vidéo est ouverte à part."));
    let back = call.main.unwrap();
    assert_eq!(back.label, "Ramener");
    assert_eq!(
        back.intent,
        Some(Intent::Playback(PlaybackIntent::Move(BringBack)))
    );

    go(&mut rig, ToggleFullscreen);
    let shown = page(&rig).unwrap();
    assert_eq!(moves(&shown.watch), [ExitFullscreen]);
    let call = watch_of(&rig.harness.view()).unwrap();
    assert_eq!(call.note.as_deref(), Some("La vidéo est en plein écran."));
}

/// F532: "S'il n'a pas la place, […] le client dit d'agrandir la fenêtre ou
/// d'ouvrir la vidéo à part."
#[test]
fn without_room_the_window_is_offered() {
    let mut rig = Rig::watching(Role::Member);
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Main,
        PlayerRoom::TooSmall,
    ));
    let call = watch_of(&rig.harness.view()).unwrap();
    let said = "Pas assez de place : agrandissez la fenêtre ou ouvrez la vidéo à part.";
    assert_eq!(call.note.as_deref(), Some(said));
    let main = call.main.unwrap();
    assert_eq!(main.label, "Ouvrir à part");
    assert!(call.moves.iter().all(|one| one.goes != OpenWindow));
    rig.intent(main.intent.unwrap());
    assert_eq!(place(&rig), APART);
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Separate,
        PlayerRoom::TooSmall,
    ));
    let shown = page(&rig).unwrap().watch;
    let said = "Pas assez de place : agrandissez la fenêtre.";
    assert_eq!((shown.note.as_deref(), shown.main), (Some(said), None));
}

/// F535: "Chat ouvert, un rappel propose de revenir à l'appel ou d'ouvrir la
/// vidéo à part."
#[test]
fn outside_the_call_a_reminder_offers_both() {
    let mut rig = Rig::watching(Role::Member);
    let reminder = |rig: &Rig| rig.harness.view().call.and_then(|call| call.video);
    assert_eq!(reminder(&rig), None);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let shown = reminder(&rig).expect("a reminder");
    assert_eq!(shown.text, "Vidéo en pause chez vous.");
    assert_eq!(shown.back.label, "Revenir à l'appel");
    assert_eq!(shown.apart.label, "Ouvrir à part");
    rig.intent(shown.back.intent.unwrap());
    assert_eq!((reminder(&rig), rig.playing), (None, true));

    rig.intent(Intent::OpenHome);
    let shown = reminder(&rig).expect("on every screen");
    rig.intent(shown.apart.intent.unwrap());
    assert_eq!((place(&rig), reminder(&rig)), (APART, None));
    // Not looked at, nothing to remind of.
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    rig.intent(Intent::OpenHome);
    assert_eq!(reminder(&rig), None);
}

/// F536: refused by YouTube, the window stays, with what to do.
#[test]
fn a_video_that_fails_keeps_its_window() {
    let mut rig = apart(Role::Member);
    rig.page_says(PlayerEvent::Failed(PlayerFault::Broken));
    let shown = page(&rig).unwrap().watch;
    assert_eq!((rig.host.open_now(), &shown.place), (0, &None));
    assert_eq!(shown.moves[0].goes, BringBack);
    rig.act(PlaybackIntent::Move(ToggleFullscreen));
    assert_eq!(place(&rig), APART, "nothing to see in fullscreen");
    rig.intent(shown.main.unwrap().intent.unwrap());
    assert_eq!((place(&rig), rig.host.open_now()), (APART, 1));
}

/// F464, F535: the last place of the window is kept, apart from those of the
/// shares, and moving it closes nothing.
#[test]
fn the_place_of_the_window_is_kept() {
    let mut rig = apart(Role::Member);
    let placement = WindowPlacement {
        screen: "main".to_owned(),
        bounds: ScreenRect::new(10, 20, 800, 600).unwrap(),
    };
    rig.intent(Intent::ToggleServerMenu);
    rig.intent(Intent::PlacePlayerWindow(placement.clone()));
    assert_eq!(rig.harness.model.server_menu, Some(A));
    let commands = rig
        .harness
        .intent(Intent::Playback(PlaybackIntent::Move(BringBack)));
    let saved = |command: &Command| matches!(command, Command::SaveAudio(_));
    assert_eq!(commands.iter().filter(|one| saved(one)).count(), 1);
    // Late: the window is closed.
    let late = WindowPlacement {
        screen: "other".to_owned(),
        ..placement.clone()
    };
    rig.intent(Intent::PlacePlayerWindow(late));
    rig.act(PlaybackIntent::Move(OpenWindow));
    assert_eq!(page(&rig).unwrap().kept, Some(placement));
}

/// F528: the banner of the window moves too, whatever the main one shows, and
/// not once out of sight.
#[test]
fn the_banner_of_the_window_moves_while_it_is_seen() {
    let mut rig = apart(Role::Member);
    let due = |rig: &Rig| {
        let model = &rig.harness.model;
        model.banner_moves_in(&rig.harness.states)
    };
    rig.intent(Intent::OpenSettings);
    window(&mut rig, WindowSeen::Reduced);
    assert!(due(&rig).is_some());
    let reduced = WindowLook {
        seen: WindowSeen::Reduced,
        fullscreen: false,
        overlapped: false,
    };
    looks(&mut rig, WindowOf::PlayerSeparate, reduced);
    assert_eq!(due(&rig), None);
    // It has no banner for the music, and nothing to draw once the video is over.
    let mut rig = apart(Role::Member);
    window(&mut rig, WindowSeen::Reduced);
    rig.changed(Some(current(
        item(7, PlaybackMedia::Video, BOB),
        PlaybackState::Paused,
        60,
    )));
    rig.music(9, PlaybackState::Playing);
    assert_eq!(due(&rig), None, "the music is not drawn there");
    rig.told(ended(SALON, PlaybackMedia::Video));
    assert_eq!(due(&rig), None);
}

/// F559: while a video plays in the page, the information banner goes over the
/// call, where it takes no room from the player; anywhere else, at the top.
#[test]
fn a_banner_never_takes_the_room_of_the_player() {
    let mut rig = Rig::watching(Role::Member);
    assert!(rig.harness.view().notice_over_the_call());
    go(&mut rig, OpenWindow);
    assert!(!rig.harness.view().notice_over_the_call());
    go(&mut rig, BringBack);
    assert!(rig.harness.view().notice_over_the_call());
    rig.harness.intent(Intent::OpenHome);
    assert!(!rig.harness.view().notice_over_the_call());
}
