//! Whether the backdrop moves, seen from the screen (F496 to F498).

use super::Harness;
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::{FixedBackdrop, ThemeChoice};
use crate::desktop::MotionPreference;

fn moves(harness: &Harness) -> bool {
    harness.view().backdrop_scene(true).moves()
}

/// Harness on "Neon", which moves.
fn neon() -> Harness {
    let mut harness = Harness::new();
    harness.intent(Intent::SetTheme(ThemeChoice::Neon));
    assert!(moves(&harness));
    harness
}

/// F496: the three new themes move by default; "System", "Light" and "Dark"
/// never do.
#[test]
fn only_the_new_themes_move() {
    let mut harness = Harness::new();
    for (theme, expected) in [
        (ThemeChoice::System, false),
        (ThemeChoice::Light, false),
        (ThemeChoice::Dark, false),
        (ThemeChoice::Neon, true),
        (ThemeChoice::BlackAndRed, true),
        (ThemeChoice::LightLines, true),
    ] {
        harness.intent(Intent::SetTheme(theme));
        assert_eq!(moves(&harness), expected, "{theme:?}");
    }
}

/// F497: still while the window is not the active one, while the settings hide
/// the backdrop, and when the system asks for fewer animations; a window that
/// lets it be seen changes nothing.
#[test]
fn the_backdrop_stops_when_out_of_sight_or_asked() {
    let mut harness = neon();
    assert!(!harness.view().backdrop_scene(false).moves());
    harness.intent(Intent::OpenSettings);
    assert!(!moves(&harness), "hidden by the settings");
    harness.intent(Intent::Cancel);
    assert!(moves(&harness));
    harness.intent(Intent::OpenAddServer);
    assert!(harness.view().modal.is_some());
    assert!(moves(&harness), "seen around the form");
    harness.model.desktop.motion = MotionPreference::Reduced;
    assert!(!moves(&harness));
}

/// F498: "Fixed backdrop", taken in the "Appearance" tab, is saved and holds
/// whatever the theme; unticked, the backdrop moves again.
#[test]
fn a_fixed_backdrop_holds_for_every_theme() {
    let mut harness = neon();
    let mut toggle = |expected: FixedBackdrop| {
        harness.intent(Intent::OpenSettings);
        harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
        let commands = harness.intent(Intent::ToggleFixedBackdrop);
        let [Command::SaveInterface(prefs)] = commands.as_slice() else {
            panic!("setting not saved: {commands:?}");
        };
        assert_eq!(prefs.fixed_backdrop, expected);
        harness.intent(Intent::Cancel);
        [
            ThemeChoice::Neon,
            ThemeChoice::BlackAndRed,
            ThemeChoice::LightLines,
        ]
        .map(|theme| {
            harness.intent(Intent::SetTheme(theme));
            moves(&harness)
        })
    };
    assert_eq!(toggle(FixedBackdrop::On), [false; 3]);
    assert_eq!(toggle(FixedBackdrop::Off), [true; 3]);
}
