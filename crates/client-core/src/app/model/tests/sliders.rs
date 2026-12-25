//! R6: each slider is a continuous bar; a click or drag on
//! the bar places the value under the point, bounded and rounded to the step, and
//! the handle follows. Expected values written apart from the model's calculation.

use super::share_watch::{CAROLE, only_viewer, two_shares, watch};
use super::{BOB, Harness, open_card, slide, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, Slider};
use crate::app::view::{ModalView, SettingsView, SliderView};
use disvoice_protocol::Role;

/// Clicks the edges and the middle of the bar, then beyond each edge,
/// and compares the displayed value and the handle's place with the
/// expected ones; `shown` reads the slider in the screen.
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
            other => panic!("audio tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// Share volume: from 0 to 200%.
#[test]
fn share_volume_along_the_bar() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let shown = |harness: &Harness| only_viewer(harness).sound.expect("sound").volume;
    click_along(
        &mut harness,
        Slider::ShareVolume(user(BOB)),
        ["0 %", "100 %", "200 %"],
        shown,
    );
}

/// A user's volume, on their card: from 0 to 200%.
#[test]
fn user_volume_along_the_bar() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::SelectServer(super::share::A));
    harness.intent(open_card(BOB));
    let shown = |harness: &Harness| match harness.view().modal {
        Some(ModalView::MemberCard(card)) => card.volume.expect("volume"),
        other => panic!("card expected, got {other:?}"),
    };
    let slider = Slider::UserVolume(user(BOB));
    click_along(&mut harness, slider, ["0 %", "100 %", "200 %"], shown);
}

/// Sounds volume: from 0 to 100%.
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

/// Gain: from -20 to +20 dB.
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

/// Threshold: from -70 to 0 dBFS.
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

/// Writes of `commands`, with the saved sounds volume.
fn saved_cue_volumes(commands: &[Command]) -> Vec<u16> {
    commands
        .iter()
        .map(|command| match command {
            Command::SaveAudio(prefs) => prefs.audio.cue_volume.percent(),
            other => panic!("only a save is expected, got {other:?}"),
        })
        .collect()
}

/// R6: a drag sends a point at each movement; the value follows the
/// point, rounded to the step, without writing anything; the release writes
/// only once, with the last value.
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
    // Released a second time (on the bar then elsewhere): nothing more.
    let again = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&again), [] as [u16; 0]);
}

/// R6: a simple click (press then release) writes once.
#[test]
fn a_click_saves_once() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert!(harness.intent(slide(Slider::CueVolume, 200)).is_empty());
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [20]);
}

/// R6: a drag that returns to the starting value (50%) does not write.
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

/// R6: released off the bar, under a popup opened in the meantime, the
/// drag is saved all the same; the release of another slider
/// saves nothing.
#[test]
fn a_release_anywhere_saves() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(slide(Slider::CueVolume, 1300));
    let other = harness.intent(Intent::ReleaseSlider(Slider::Gain));
    assert_eq!(saved_cue_volumes(&other), [] as [u16; 0]);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none(), "settings closed again");
    let released = harness.intent(Intent::ReleaseSlider(Slider::CueVolume));
    assert_eq!(saved_cue_volumes(&released), [100]);
}

/// F463: the volume the next share starts at is saved even when the share
/// dragged comes back to where it was, another having been set meanwhile.
#[test]
fn the_volume_of_the_next_share_is_always_saved() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    watch(&mut harness, CAROLE);
    let starts_at = |commands: &[Command]| match commands {
        [Command::SaveAudio(prefs)] => Some(prefs.audio.share_volume.percent()),
        _ => None,
    };
    let bob = Slider::ShareVolume(user(BOB));
    let carole = Slider::ShareVolume(user(CAROLE));
    harness.intent(slide(bob, 250));
    let released = harness.intent(Intent::ReleaseSlider(bob));
    assert_eq!(starts_at(&released), Some(50));
    harness.intent(slide(carole, 300));
    harness.intent(slide(carole, 500));
    let released = harness.intent(Intent::ReleaseSlider(carole));
    assert_eq!(starts_at(&released), Some(100));
}

/// R6: same rule for the call bar's voices volume, that
/// of a user and that of the share; a slider whose release
/// was lost is saved when another is grabbed.
#[test]
fn every_volume_saves_on_release() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    for slider in [Slider::VoiceVolume, Slider::ShareVolume(user(BOB))] {
        assert!(harness.intent(slide(slider, 100)).is_empty());
        assert!(harness.intent(slide(slider, 300)).is_empty());
        let released = harness.intent(Intent::ReleaseSlider(slider));
        assert!(
            matches!(released.as_slice(), [Command::SaveAudio(_)]),
            "{slider:?} : {released:?}"
        );
    }
    harness.intent(slide(Slider::VoiceVolume, 700));
    let switched = harness.intent(slide(Slider::ShareVolume(user(BOB)), 900));
    assert!(
        matches!(switched.as_slice(), [Command::SaveAudio(prefs)] if prefs.voice_volume.percent() == 70),
        "{switched:?}"
    );
    harness.intent(Intent::ReleaseSlider(Slider::ShareVolume(user(BOB))));

    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::SelectServer(super::share::A));
    harness.intent(open_card(BOB));
    let slider = Slider::UserVolume(user(BOB));
    assert!(harness.intent(slide(slider, 100)).is_empty());
    let released = harness.intent(Intent::ReleaseSlider(slider));
    assert!(
        matches!(released.as_slice(), [Command::SaveAudio(_)]),
        "{released:?}"
    );
}
