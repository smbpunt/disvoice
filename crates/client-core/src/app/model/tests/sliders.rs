//! F155 : sur chaque curseur à cases, un clic sur chaque case en fait la
//! dernière case allumée, et la valeur affichée est la sienne. Valeurs
//! attendues écrites à part du calcul du modèle.

use super::share_watch::{two_shares, watch};
use super::{BOB, Harness, user};
use crate::app::intent::{Intent, Slider};
use crate::app::view::{ModalView, SettingsView, SliderView};
use disvoice_protocol::Role;

/// Clique chaque case du curseur et compare, case par case, la valeur
/// affichée à celle attendue ; `shown` lit le curseur dans l'écran.
fn click_every_cell(
    harness: &mut Harness,
    slider: Slider,
    expected: &[String],
    shown: impl Fn(&Harness) -> SliderView,
) {
    assert_eq!(
        usize::from(shown(harness).cells),
        expected.len(),
        "{slider:?}"
    );
    for (cell, value) in (0u16..).zip(expected) {
        harness.intent(Intent::Slide(slider, cell));
        let view = shown(harness);
        assert_eq!(
            (view.lit, view.value.as_str()),
            (cell + 1, value.as_str()),
            "{slider:?}, case {cell}"
        );
    }
    // Hors du curseur : rien ne change.
    let cells = shown(harness).cells;
    assert!(harness.intent(Intent::Slide(slider, cells)).is_empty());
}

fn percents(cells: u32) -> Vec<String> {
    (1..=cells).map(|cell| format!("{} %", cell * 10)).collect()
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

/// Volume du partage : 20 cases de 10 % ; la 10e vaut 100 % (et non
/// 90 %, le bug de F155).
#[test]
fn every_share_volume_cell() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let shown = |harness: &Harness| harness.view().share.viewer.expect("regardé").volume;
    click_every_cell(&mut harness, Slider::ShareVolume, &percents(20), shown);
    harness.intent(Intent::Slide(Slider::ShareVolume, 9));
    assert_eq!(shown(&harness).value, "100 %");
}

/// Volume d'un utilisateur, sur sa fiche : 20 cases de 10 %.
#[test]
fn every_user_volume_cell() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::SelectServer(super::share::A));
    harness.intent(Intent::OpenUser(user(BOB)));
    let shown = |harness: &Harness| match harness.view().modal {
        Some(ModalView::User(card)) => card.volume.expect("volume"),
        other => panic!("fiche attendue, reçu {other:?}"),
    };
    let slider = Slider::UserVolume(user(BOB));
    click_every_cell(&mut harness, slider, &percents(20), shown);
}

/// Volume des sons : 10 cases de 10 %.
#[test]
fn every_cue_volume_cell() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.cue_volume.clone());
    click_every_cell(&mut harness, Slider::CueVolume, &percents(10), shown);
}

/// Gain : 20 cases de 2 dB, de -18 à +20 dB.
#[test]
fn every_gain_cell() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let expected: Vec<_> = (1..=20)
        .map(|cell| format!("{:+} dB", -20 + 2 * cell))
        .collect();
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.gain.clone());
    click_every_cell(&mut harness, Slider::Gain, &expected, shown);
}

/// Seuil : 20 cases sur 70 dB, 3 ou 4 dB d'une case à l'autre, de -66 à
/// 0 dBFS.
#[test]
fn every_threshold_cell() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let expected: Vec<_> = [
        -66, -63, -59, -56, -52, -49, -45, -42, -38, -35, -31, -28, -24, -21, -17, -14, -10, -7,
        -3, 0,
    ]
    .iter()
    .map(|dbfs| format!("{dbfs} dBFS"))
    .collect();
    let shown = |harness: &Harness| audio_slider(harness, |audio| audio.threshold.clone());
    click_every_cell(&mut harness, Slider::Threshold, &expected, shown);
}
