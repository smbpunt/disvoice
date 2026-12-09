//! R6 : chaque curseur est une barre continue ; un clic ou un glisser sur
//! la barre place la valeur sous le point, bornée et arrondie au pas, et
//! la poignée suit. Valeurs attendues écrites à part du calcul du modèle.

use super::share_watch::{two_shares, watch};
use super::{BOB, Harness, slide, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, Slider};
use crate::app::view::{ModalView, SettingsView, SliderView};
use disvoice_protocol::Role;

/// Clique les bords et le milieu de la barre, puis au-delà de chaque bord,
/// et compare la valeur affichée et la place de la poignée à celles
/// attendues ; `shown` lit le curseur dans l'écran.
fn click_along(
    harness: &mut Harness,
    slider: Slider,
    [low, middle, high]: [&str; 3],
    shown: impl Fn(&Harness) -> SliderView,
) {
    let cases = [
        (0, low, 0),
        (500, middle, 500),
        (1000, high, 1000),
        (-300, low, 0),
        (1400, high, 1000),
    ];
    for (permille, value, handle) in cases {
        harness.intent(slide(slider, permille));
        let view = shown(harness);
        assert_eq!(
            (view.value.as_str(), view.permille),
            (value, handle),
            "{slider:?}, point {permille}"
        );
    }
}

fn audio_slider(
    harness: &Harness,
    pick: fn(&crate::app::view::AudioView) -> SliderView,
) -> SliderView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => pick(&audio),
            other => panic!("onglet audio attendu, reçu {other:?}"),
        },
        other => panic!("réglages attendus, reçu {other:?}"),
    }
}

/// Volume du partage : de 0 à 200 %.
#[test]
fn share_volume_along_the_bar() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let shown = |harness: &Harness| harness.view().share.viewer.expect("regardé").volume;
    click_along(
        &mut harness,
        Slider::ShareVolume,
        ["0 %", "100 %", "200 %"],
        shown,
    );
}

/// Volume d'un utilisateur, sur sa fiche : de 0 à 200 %.
#[test]
fn user_volume_along_the_bar() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::SelectServer(super::share::A));
    harness.intent(Intent::OpenUser(user(BOB)));
    let shown = |harness: &Harness| match harness.view().modal {
        Some(ModalView::User(card)) => card.volume.expect("volume"),
        other => panic!("fiche attendue, reçu {other:?}"),
    };
    let slider = Slider::UserVolume(user(BOB));
    click_along(&mut harness, slider, ["0 %", "100 %", "200 %"], shown);
}

/// Volume des sons : de 0 à 100 %.
#[test]
fn cue_volume_along_the_bar() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.cue_volume.clone());
    click_along(
        &mut harness,
        Slider::CueVolume,
        ["0 %", "50 %", "100 %"],
        shown,
    );
}

/// Gain : de -20 à +20 dB.
#[test]
fn gain_along_the_bar() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.gain.clone());
    click_along(
        &mut harness,
        Slider::Gain,
        ["-20 dB", "+0 dB", "+20 dB"],
        shown,
    );
}

/// Seuil : de -70 à 0 dBFS.
#[test]
fn threshold_along_the_bar() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.threshold.clone());
    click_along(
        &mut harness,
        Slider::Threshold,
        ["-70 dBFS", "-35 dBFS", "0 dBFS"],
        shown,
    );
}

/// Écritures de `commands`, avec le volume des sons enregistré.
fn saved_cue_volumes(commands: &[Command]) -> Vec<u16> {
    commands
        .iter()
        .map(|command| match command {
            Command::SaveAudio(prefs) => prefs.audio.cue_volume.percent(),
            other => panic!("seul un enregistrement est attendu, reçu {other:?}"),
        })
        .collect()
}

/// R6 : un glisser envoie un point à chaque mouvement ; la valeur suit le
/// point, arrondie au pas, sans rien écrire ; le relâchement écrit une
/// seule fois, avec la dernière valeur.
#[test]
fn a_drag_sets_the_value_under_the_pointer() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let moves = [
        (-20, 0),
        (0, 0),
        (120, 10),
        (130, 10),
        (333, 30),
        (777, 80),
        (1000, 100),
        (1250, 100),
        (640, 60),
    ];
    for (permille, percent) in moves {
        let commands = harness.intent(slide(Slider::CueVolume, permille));
        assert_eq!(
            saved_cue_volumes(&commands),
            [] as [u16; 0],
            "point {permille}"
        );
        assert_eq!(
            harness.model.prefs.audio.cue_volume.percent(),
            percent,
            "point {permille}"
        );
    }
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [60]);
    // Relâché une seconde fois (sur la barre puis ailleurs) : rien de plus.
    let again = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&again), [] as [u16; 0]);
}

/// R6 : un simple clic (appui puis relâchement) écrit une fois.
#[test]
fn a_click_saves_once() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert!(harness.intent(slide(Slider::CueVolume, 200)).is_empty());
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [20]);
}

/// R6 : un glisser qui revient à la valeur de départ (50 %) n'écrit pas.
#[test]
fn a_drag_back_to_the_start_saves_nothing() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    for permille in [500, 900, 100, 500] {
        harness.intent(slide(Slider::CueVolume, permille));
    }
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [] as [u16; 0]);
}

/// R6 : relâché hors de la barre, sous une popup ouverte entre-temps, le
/// glisser est quand même enregistré ; le relâchement d'un autre curseur
/// n'enregistre rien.
#[test]
fn a_release_anywhere_saves() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(slide(Slider::CueVolume, 1300));
    let other = harness.intent(Intent::ReleaseSlider(Slider::Gain));
    assert_eq!(saved_cue_volumes(&other), [] as [u16; 0]);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none(), "réglages refermés");
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [100]);
}

/// R6 : même règle pour le volume des voix de la barre d'appel, celui
/// d'un utilisateur et celui du partage ; un curseur dont le relâchement
/// s'est perdu est enregistré quand un autre est saisi.
#[test]
fn every_volume_saves_on_release() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    for slider in [Slider::VoiceVolume, Slider::ShareVolume] {
        assert!(harness.intent(slide(slider, 100)).is_empty());
        assert!(harness.intent(slide(slider, 300)).is_empty());
        let released = harness.intent(Intent::ReleaseSlider(slider));
        assert!(
            matches!(released.as_slice(), [Command::SaveAudio(_)]),
            "{slider:?} : {released:?}"
        );
    }
    harness.intent(slide(Slider::VoiceVolume, 700));
    let switched = harness.intent(slide(Slider::ShareVolume, 900));
    assert!(
        matches!(switched.as_slice(), [Command::SaveAudio(prefs)] if prefs.voice_volume.percent() == 70),
        "{switched:?}"
    );
    harness.intent(Intent::ReleaseSlider(Slider::ShareVolume));

    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::SelectServer(super::share::A));
    harness.intent(Intent::OpenUser(user(BOB)));
    let slider = Slider::UserVolume(user(BOB));
    assert!(harness.intent(slide(slider, 100)).is_empty());
    let released = harness.intent(Intent::ReleaseSlider(slider));
    assert!(
        matches!(released.as_slice(), [Command::SaveAudio(_)]),
        "{released:?}"
    );
}
