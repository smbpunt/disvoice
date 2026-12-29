//! The bar under the video (F528), as the call view and the windows of the
//! player draw it: every state of it, in both languages.

use super::super::DISCUSSION;
use super::bar::{fullscreen, moves};
use super::watch::watch_of;
use super::windows::{apart, go, page};
use super::*;
use crate::app::model::share_viewer::ViewerMove::ToggleFullscreen;
use crate::app::view::{BarLine, CallView, CenterView, VideoBar};
use crate::i18n::Lang;
use crate::player::{PlayerError, PointerOver};

const LANGUAGES: [(Lang, &str); 2] = [(Lang::Fr, "fr-FR"), (Lang::En, "en-US")];

fn call(rig: &Rig) -> CallView {
    match rig.harness.server_view().center {
        CenterView::Call(call) => *call,
        other => panic!("the call expected, got {other:?}"),
    }
}

/// What the bar of the call says and offers, as a person reads it: the line,
/// the main button, and whether it answers.
fn read(rig: &Rig) -> (String, Option<(String, bool)>) {
    let call = call(rig);
    let bar = call.video_bar().expect("a bar");
    let line = match bar.line() {
        BarLine::Said(note) => note.to_owned(),
        BarLine::Usual { state, requester } => {
            let state = state.map(|state| format!("{state} | ")).unwrap_or_default();
            format!("{state}{requester}")
        }
    };
    let main = bar.watch.main.as_ref();
    let main = main.map(|main| (main.label.clone(), main.intent.is_some()));
    (line, main)
}

/// The bar once `rig` is in this state, in French then in English.
fn says(rig: &mut Rig, expected: [(&str, Option<(&str, bool)>); 2]) {
    for ((lang, code), (line, main)) in LANGUAGES.into_iter().zip(expected) {
        rig.harness.model.system_language(code);
        let main = main.map(|(label, active)| (label.to_owned(), active));
        assert_eq!(read(rig), (line.to_owned(), main), "{lang:?}");
    }
    rig.harness.model.system_language("fr-FR");
}

fn stands(rig: &mut Rig, state: PlaybackState) {
    let video = item(7, PlaybackMedia::Video, BOB);
    rig.changed(Some(current(video, state, 60)));
}

/// F528: before "Watch", the bar is already there, with who asked for the
/// video, and says whether it waits, loads or is paused.
#[test]
fn before_watching_each_state_is_said() {
    let mut rig = Rig::new(Role::Member);
    assert_eq!(call(&rig).video_bar(), None);
    for (state, french, english) in [
        (PlaybackState::Playing, "", ""),
        (PlaybackState::Waiting, "En attente | ", "Waiting | "),
        (PlaybackState::Loading, "Chargement… | ", "Loading… | "),
        (PlaybackState::Paused, "En pause | ", "Paused | "),
    ] {
        stands(&mut rig, state);
        let french = format!("{french}Demandé par bob");
        let english = format!("{english}Requested by bob");
        let watch = |label| Some((label, true));
        says(
            &mut rig,
            [(&french, watch("Regarder")), (&english, watch("Watch"))],
        );
        assert!(call(&rig).video_bar().unwrap().offers());
    }
}

/// F530, F538: greyed, "Watch" stays in its place and the bar says why.
#[test]
fn a_greyed_watch_says_why() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    let link = crate::servers::VoiceStatus::Joining(channel(SALON));
    rig.event(ServerEventKind::Voice(link));
    let (french, english) = (
        "La liaison vocale n'est pas établie.",
        "The voice link is not established.",
    );
    let greyed = [("Regarder", false), ("Watch", false)].map(Some);
    says(&mut rig, [(french, greyed[0]), (english, greyed[1])]);

    let mut rig = Rig::new(Role::Member);
    rig.harness
        .model
        .set_player_support(Err(PlayerError::Missing));
    rig.play(7);
    let french = "Il manque le composant web du système. Installez-le, puis relancez Disvoice.";
    let english = "The web component of the system is missing. Install it, then restart Disvoice.";
    says(&mut rig, [(french, greyed[0]), (english, greyed[1])]);
    assert!(call(&rig).video_bar().unwrap().watch.help.is_some());
}

/// F534: "Join again" goes where "Watch" was, with what is wrong; paused for
/// everyone, there is nothing to do.
#[test]
fn while_watching_the_bar_says_what_to_do() {
    let mut rig = Rig::watching(Role::Member);
    says(
        &mut rig,
        [("Demandé par bob", None), ("Requested by bob", None)],
    );
    rig.playing = false;
    rig.run(2);
    assert_eq!(rig.status(), Some(PlayerStatus::Alone));
    says(
        &mut rig,
        [
            ("En pause chez vous seulement.", Some(("Rejoindre", true))),
            ("Paused for you only.", Some(("Join again", true))),
        ],
    );
    rig.act(PlaybackIntent::Rejoin);
    rig.run(3);
    stands(&mut rig, PlaybackState::Paused);
    rig.run(3);
    says(
        &mut rig,
        [
            ("En pause | Demandé par bob", None),
            ("Paused | Requested by bob", None),
        ],
    );
}

/// F532: without room for the player, the bar says it and offers its window.
#[test]
fn without_room_the_bar_offers_another_window() {
    let mut rig = Rig::watching(Role::Member);
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Main,
        PlayerRoom::TooSmall,
    ));
    says(
        &mut rig,
        [
            (
                "Pas assez de place : agrandissez la fenêtre ou ouvrez la vidéo à part.",
                Some(("Ouvrir à part", true)),
            ),
            (
                "Not enough room: make the window larger or open the video in its own window.",
                Some(("Open in its own window", true)),
            ),
        ],
    );
}

/// F535: seen elsewhere, the bar of the call stays, to bring the video back.
#[test]
fn watched_elsewhere_the_bar_of_the_call_brings_it_back() {
    let mut rig = apart(Role::Member);
    says(
        &mut rig,
        [
            ("La vidéo est ouverte à part.", Some(("Ramener", true))),
            (
                "The video is open in its own window.",
                Some(("Dock back", true)),
            ),
        ],
    );
    assert!(!call(&rig).seats_the_player());
}

/// F528: what is too long for the bar is read whole under the pointer.
#[test]
fn everything_is_read_under_the_pointer() {
    let mut rig = Rig::watching(Role::Member);
    rig.playing = false;
    rig.run(2);
    stands(&mut rig, PlaybackState::Playing);
    let call = call(&rig);
    assert_eq!(
        call.video_bar().map(VideoBar::whole).as_deref(),
        Some("En pause chez vous seulement. · Demandé par bob · Un titre")
    );
}

/// F521: the music has its banner, and is never taken for the video.
#[test]
fn the_music_has_no_bar_of_the_video() {
    let mut rig = Rig::new(Role::Member);
    rig.music(9, PlaybackState::Playing);
    let alone = call(&rig);
    assert_eq!(alone.video_bar(), None);
    assert!(alone.music_banner().is_some());
    rig.play(7);
    let both = call(&rig);
    let video = PlaybackMedia::Video;
    let orders = both.video_bar().expect("a bar").banner.queue.clone();
    assert!(format!("{orders:?}").contains(&format!("{video:?}")));
    assert!(both.music_banner().is_some() && !both.seats_the_player());
    let watching = {
        rig.harness.model.interface.youtube = YoutubeAgreement::Given;
        rig.act(PlaybackIntent::Watch);
        call(&rig)
    };
    assert!(watching.seats_the_player());
    assert!(watching.video_bar().is_some() && watching.music_banner().is_none());
}

/// F528: the bar of the fullscreen is gone, then back at the first move; that
/// of the separate window behind it stays.
#[test]
fn only_the_fullscreen_loses_its_bar() {
    let mut rig = fullscreen(Role::Member);
    let has = |rig: &Rig, at| page(rig).unwrap().video_bar(at).is_some();
    assert!(has(&rig, PlayerWindow::Fullscreen));
    rig.run(3);
    assert!(!has(&rig, PlayerWindow::Fullscreen));
    assert!(has(&rig, PlayerWindow::Separate));
    moves(&mut rig, PointerOver::Elsewhere);
    assert!(has(&rig, PlayerWindow::Fullscreen));
}

/// F528: a bar that is gone is not drawn again for the time that goes by, and
/// does not wake the engine.
#[test]
fn a_bar_that_is_gone_costs_nothing() {
    let due = |rig: &Rig| {
        let model = &rig.harness.model;
        model.banner_moves_in(&rig.harness.states)
    };
    let mut rig = fullscreen(Role::Member);
    // Only the bar of the fullscreen is left to draw.
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let before = page(&rig).unwrap();
    assert!(due(&rig).is_some());
    advance(&mut rig.harness, Duration::from_secs(1));
    let after = page(&rig).unwrap();
    assert!(!after.looks_like(&before, PlayerWindow::Fullscreen));
    rig.run(3);
    let gone = page(&rig).unwrap();
    assert_eq!(due(&rig), None);
    advance(&mut rig.harness, Duration::from_secs(1));
    let later = page(&rig).unwrap();
    assert!(later.looks_like(&gone, PlayerWindow::Fullscreen));
    assert!(!later.looks_like(&gone, PlayerWindow::Separate));
    assert!(!after.looks_like(&later, PlayerWindow::Fullscreen));

    // Left behind, the separate window still shows the time.
    let mut rig = apart(Role::Member);
    go(&mut rig, ToggleFullscreen);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    rig.run(10);
    assert_eq!(
        page(&rig).unwrap().video_bar(PlayerWindow::Fullscreen),
        None
    );
    assert!(due(&rig).is_some());
}

/// D5: the headset is advised on "Watch", not once the video plays.
#[test]
fn the_headset_is_advised_before_watching_only() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    let advice = |rig: &Rig| watch_of(&rig.harness.view()).and_then(|view| view.advice);
    assert!(advice(&rig).unwrap().starts_with("Casque conseillé"));
    rig.harness
        .model
        .set_player_support(Err(PlayerError::Missing));
    assert_eq!(advice(&rig), None, "greyed, it says why");
    assert_eq!(advice(&Rig::watching(Role::Member)), None);
}
