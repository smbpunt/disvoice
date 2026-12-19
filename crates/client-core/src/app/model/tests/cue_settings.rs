//! Interface sounds settings (F357 to F359): the single rule of the sounds
//! with its switches, the list of the "Audio and microphone" tab, "Listen"
//! and the switches kept from one launch to the next.

use disvoice_protocol::Status;

use super::Harness;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{CueIntent, Intent};
use crate::app::model::alerts::cue_allowed;
use crate::app::view::{AudioView, CueCategoryView, ModalView, SettingsView};
use crate::audio::{CueCategory, CueKind, CueSwitches, MuteState, Toggle};

/// Audio tab of the settings page.
fn audio(harness: &Harness) -> AudioView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => *audio,
            other => panic!("audio tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

fn category(harness: &Harness, category: CueCategory) -> CueCategoryView {
    audio(harness)
        .sounds
        .into_iter()
        .find(|view| view.category == category)
        .expect("category shown")
}

fn cue(action: CueIntent) -> Intent {
    Intent::Cues(action)
}

/// F358, F60, F138, F291: for each sound, the rule plays it only when
/// "Interface sounds", its category and itself are on, outside "Do not
/// disturb", headset open (except "Headset muted").
#[test]
fn the_cue_rule_follows_every_switch() {
    use Status::{DoNotDisturb, Online};
    let open = MuteState::Open;
    for kind in CueKind::ALL {
        let mut switches = CueSwitches::default();
        assert!(cue_allowed(kind, &switches, open, Online), "{kind:?}");
        switches.flip_enabled();
        assert!(!cue_allowed(kind, &switches, open, Online), "{kind:?}");
        switches.flip_enabled();
        switches.flip_category(kind.category());
        assert!(!cue_allowed(kind, &switches, open, Online), "{kind:?}");
        switches.flip_category(kind.category());
        switches.flip_cue(kind);
        assert!(!cue_allowed(kind, &switches, open, Online), "{kind:?}");
        switches.flip_cue(kind);
        assert!(
            !cue_allowed(kind, &switches, open, DoNotDisturb),
            "{kind:?}"
        );
        assert_eq!(
            cue_allowed(kind, &switches, MuteState::Deafened, Online),
            kind == CueKind::Deafened,
            "{kind:?}"
        );
        // Another sound switched off, another category switched off: nothing
        // changes for this one.
        for other in CueKind::ALL.into_iter().filter(|other| *other != kind) {
            switches.flip_cue(other);
        }
        for other in CueCategory::ALL
            .into_iter()
            .filter(|other| *other != kind.category())
        {
            switches.flip_category(other);
        }
        assert!(cue_allowed(kind, &switches, open, Online), "{kind:?}");
    }
}

/// F357, F358: the tab lists the five categories and their 21 sounds, all
/// on by default; a category switched off dims its sounds without
/// touching their switches, and each finds its setting again when it is
/// switched back on. Each change is saved, and the model's rule follows.
#[test]
fn a_category_switched_back_on_restores_its_cues() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let view = audio(&harness);
    assert_eq!(view.sounds.len(), 5);
    let rows: Vec<_> = view.sounds.iter().flat_map(|c| c.cues.iter()).collect();
    assert_eq!(rows.len(), 21);
    assert!(view.sounds.iter().all(|c| c.on));
    assert!(rows.iter().all(|row| row.on && !row.dimmed));
    assert_eq!(view.sounds[0].title, "Arrivées et départs en vocal");
    assert_eq!(rows[0].label, "Arrivée");
    assert_eq!(rows[0].listen_label, "Écouter");

    let saved = |commands: Vec<Command>| matches!(commands.as_slice(), [Command::SaveAudio(_)]);
    assert!(saved(
        harness.intent(cue(CueIntent::ToggleCue(CueKind::Left)))
    ));
    let voice = CueCategory::VoiceMoves;
    assert!(saved(harness.intent(cue(CueIntent::ToggleCategory(voice)))));
    let off = category(&harness, voice);
    assert!(!off.on);
    let states: Vec<(bool, bool)> = off.cues.iter().map(|row| (row.on, row.dimmed)).collect();
    assert_eq!(
        states,
        [(true, true), (false, true), (true, true), (true, true)]
    );
    assert!(harness.model.cue_command(CueKind::Joined).is_none());
    assert!(category(&harness, CueCategory::Messages).cues[0].on);
    assert!(harness.model.cue_command(CueKind::Mention).is_some());

    assert!(saved(harness.intent(cue(CueIntent::ToggleCategory(voice)))));
    let back = category(&harness, voice);
    let states: Vec<bool> = back.cues.iter().map(|row| row.on && !row.dimmed).collect();
    assert_eq!(states, [true, false, true, true]);
    assert!(harness.model.cue_command(CueKind::Joined).is_some());
    assert!(harness.model.cue_command(CueKind::Left).is_none());
}

/// F359, S1: "Listen" plays the sound everything switched off, headset
/// muted and in "Do not disturb", without saving anything.
#[test]
fn listen_plays_even_switched_off_and_in_do_not_disturb() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(cue(CueIntent::ToggleAll));
    harness.intent(cue(CueIntent::ToggleCategory(CueCategory::Messages)));
    harness.intent(cue(CueIntent::ToggleCue(CueKind::Message)));
    harness.model.prefs.audio.mute = MuteState::Deafened;
    harness.model.presence.chosen = Status::DoNotDisturb;
    for kind in CueKind::ALL {
        assert!(harness.model.cue_command(kind).is_none(), "{kind:?}");
        let commands = harness.intent(cue(CueIntent::Listen(kind)));
        assert!(
            matches!(commands.as_slice(), [Command::ListenCue(heard)] if *heard == kind),
            "{kind:?}"
        );
    }
}

/// F357: the switches are kept in `audio.json` and read back at the next
/// launch.
#[test]
fn cue_switches_are_kept_across_launches() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(cue(CueIntent::ToggleCategory(CueCategory::AdminActions)));
    let commands = harness.intent(cue(CueIntent::ToggleCue(CueKind::DirectMessage)));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("save expected");
    };
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    let switches = &reloaded.cues;
    assert_eq!(switches.category(CueCategory::AdminActions), Toggle::Off);
    assert_eq!(switches.cue(CueKind::DirectMessage), Toggle::Off);
    assert_eq!(switches.category(CueCategory::Messages), Toggle::On);
    assert_eq!(switches.cue(CueKind::Kicked), Toggle::On);
    assert_eq!(reloaded, **prefs);
}
