//! V1.3 settings: tab order and "Shortcuts" tab (F142), folded advanced audio
//! settings (F146), "About" (F147), log export (F148) and logs opened by the
//! triple click on the version (F149).

use std::path::PathBuf;

use disvoice_protocol::Role;

use super::Harness;
use crate::app::about::{AboutInfo, BuildInfo, SystemInfo};
use crate::app::audio_prefs::Disclosure;
use crate::app::command::Command;
use crate::app::intent::LogLevelFilter;
use crate::app::intent::{Intent, KeyPress, ModifierKey, Modifiers, SettingsTab};
use crate::app::log_view::LogLevel;
use crate::app::view::{
    AboutView, AudioView, ExportStatus, ModalView, SettingsView, ShortcutsView,
};
use crate::audio::{
    Activation, InputBinding, InputError, MicTestAction, MicTestPhase, MouseButton,
};
use crate::i18n::Lang;
use crate::input::{KeyboardStyle, ShortcutAction, ShortcutLine, Shortcuts};

fn page(harness: &Harness) -> SettingsView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => *settings,
        other => panic!("settings page expected, got {other:?}"),
    }
}

fn audio(harness: &Harness) -> AudioView {
    match page(harness) {
        SettingsView::Audio(audio) => *audio,
        other => panic!("audio tab expected, got {other:?}"),
    }
}

fn shortcuts(harness: &Harness) -> ShortcutsView {
    match page(harness) {
        SettingsView::Shortcuts(shortcuts) => shortcuts,
        other => panic!("shortcuts tab expected, got {other:?}"),
    }
}

fn about(harness: &Harness) -> AboutView {
    match page(harness) {
        SettingsView::About(about) => *about,
        other => panic!("about tab expected, got {other:?}"),
    }
}

fn open(harness: &mut Harness, tab: SettingsTab) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(tab));
}

/// F142, F147, F161 and F61: "Audio et micro", "Raccourcis",
/// "Notifications", "Apparence", "Profil", "À propos", in that order; no
/// more "Journaux" tab.
#[test]
fn the_tabs_come_in_the_spec_order() {
    let labels = SettingsTab::ALL.map(|tab| tab.text(Lang::Fr));
    assert_eq!(
        labels,
        [
            "Audio et micro",
            "Raccourcis",
            "Notifications",
            "Apparence",
            "Profil",
            "À propos"
        ]
    );
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert_eq!(page(&harness).tab(), SettingsTab::Audio);
}

/// F146: folded by default; the link opens then folds, and the state goes
/// to saving (read back at the next launch, see `audio_prefs`).
#[test]
fn the_advanced_audio_settings_are_collapsed_and_their_state_is_saved() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let collapsed = audio(&harness).advanced;
    assert_eq!(collapsed, Disclosure::Collapsed);
    assert_eq!(
        collapsed.toggle_text(Lang::Fr),
        "Afficher les réglages avancés"
    );
    let commands = harness.intent(Intent::ToggleAdvancedAudio);
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu");
    };
    assert_eq!(prefs.advanced, Disclosure::Expanded);
    let expanded = audio(&harness).advanced;
    assert_eq!(
        expanded.toggle_text(Lang::Fr),
        "Masquer les réglages avancés"
    );
    // Closing and reopening the page changes nothing: it is a setting.
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenSettings);
    assert_eq!(audio(&harness).advanced, Disclosure::Expanded);
    harness.intent(Intent::ToggleAdvancedAudio);
    assert_eq!(harness.model.prefs.advanced, Disclosure::Collapsed);
}

/// F146 and F127: folding the advanced settings during "Test my
/// microphone" stops the test; folding outside a test stops nothing.
#[test]
fn collapsing_the_advanced_settings_stops_the_mic_test() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ToggleAdvancedAudio);
    harness.intent(Intent::StartMicTest);
    harness.model.mic_test_changed(MicTestPhase::Recording);
    let commands = harness.intent(Intent::ToggleAdvancedAudio);
    assert!(
        matches!(
            commands.as_slice(),
            [
                Command::SaveAudio(_),
                Command::MicTest(MicTestAction::Cancel)
            ]
        ),
        "{commands:?}"
    );
    harness.model.mic_test_changed(MicTestPhase::Idle);
    harness.intent(Intent::ToggleAdvancedAudio);
    let commands = harness.intent(Intent::ToggleAdvancedAudio);
    assert!(matches!(commands.as_slice(), [Command::SaveAudio(_)]));
}

/// F142: in push-to-talk, the audio tab shows the key and "Change the
/// key", which opens the "Shortcuts" tab; input is no longer possible from the audio tab.
#[test]
fn change_the_key_opens_the_shortcuts_tab() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::SetActivation(Activation::PushToTalk));
    let push_to_talk = audio(&harness).push_to_talk;
    assert_eq!(push_to_talk.key, "Aucune");
    assert_eq!(push_to_talk.link, "Changer la touche");
    assert!(harness.intent(Intent::StartKeyCapture).is_empty());
    assert!(!harness.view().captures_input());
    harness.intent(push_to_talk.intent);
    assert_eq!(page(&harness).tab(), SettingsTab::Shortcuts);
    let lines: Vec<_> = shortcuts(&harness)
        .rows
        .iter()
        .map(|row| row.line)
        .collect();
    let [push_to_talk, _for_admins, mic, deafen] = ShortcutLine::ALL;
    assert_eq!(lines, [push_to_talk, mic, deafen]);
    assert_eq!(
        ShortcutLine::ALL.map(|line| line.text(Lang::Fr)),
        [
            "Push-to-talk",
            "Parole prioritaire",
            "Couper ou rétablir le micro",
            "Couper ou rétablir le son"
        ]
    );
}

/// F142 and F145: "Edit" waits for a key in the tab; a shortcut
/// already taken is refused under its row, with the spec's text.
#[test]
fn a_conflict_is_shown_in_the_shortcuts_tab() {
    let mut harness = Harness::new();
    harness.model.prefs.shortcuts = Shortcuts::defaults(KeyboardStyle::Pc);
    open(&mut harness, SettingsTab::Shortcuts);
    let deafen = ShortcutLine::Toggle(ShortcutAction::ToggleDeafen);
    let row = |harness: &Harness| {
        shortcuts(harness)
            .rows
            .into_iter()
            .find(|row| row.line == deafen)
            .expect("headset row")
    };
    assert_eq!(row(&harness).button, "Modifier");
    assert_eq!(row(&harness).hint, None);
    harness.intent(Intent::EditShortcut(deafen));
    let waiting = row(&harness);
    assert!(waiting.capturing && harness.view().captures_input());
    assert_eq!(waiting.button, "Appuyez…");
    assert!(waiting.hint.is_some_and(|hint| hint.contains("Échap")));
    let press = Intent::CaptureKey(KeyPress {
        key: "m".to_owned(),
        modifiers: Modifiers::from_keys([ModifierKey::Control, ModifierKey::Shift]),
    });
    assert!(harness.intent(press).is_empty());
    assert_eq!(
        row(&harness).hint.as_deref(),
        Some("Déjà utilisé par « Couper ou rétablir le micro »")
    );
}

/// F142 and F103: a refusal to listen to the shortcuts is explained in
/// the tab with the text of F103, and offers the system settings
/// when the permission is missing.
#[test]
fn a_refused_watch_is_explained_in_the_shortcuts_tab() {
    let mut harness = Harness::new();
    open(&mut harness, SettingsTab::Shortcuts);
    assert_eq!(shortcuts(&harness).notice, None);
    harness.model.shortcut_error = Some(InputError::PermissionDenied);
    let view = shortcuts(&harness);
    let notice = view.notice.expect("explication");
    assert!(notice.contains("Surveillance des saisies"), "{notice}");
    assert!(view.system_settings);
    harness.model.shortcut_error = Some(InputError::Unavailable);
    assert!(!shortcuts(&harness).system_settings);
}

/// F142 and F103: in push-to-talk, without a microphone or headset shortcut,
/// a refusal to listen to the key is also explained in "Shortcuts";
/// a key chosen there is listened to right away, even outside voice,
/// and the explanation goes away when the listening succeeds.
#[test]
fn a_refused_push_to_talk_key_is_explained_in_the_shortcuts_tab() {
    let mut harness = Harness::new();
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.model.prefs.shortcuts = Shortcuts {
        mic: None,
        deafen: None,
    };
    harness.model.prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Middle));
    harness
        .model
        .input_watched(Err(InputError::PermissionDenied));
    open(&mut harness, SettingsTab::Shortcuts);
    let view = shortcuts(&harness);
    let notice = view.notice.expect("explication");
    assert!(notice.contains("Surveillance des saisies"), "{notice}");
    assert!(view.system_settings);

    let first = harness
        .model
        .inputs_wanted(false)
        .expect("listened to here");
    harness.intent(Intent::EditShortcut(ShortcutLine::PushToTalk));
    harness.intent(Intent::CaptureMouse(MouseButton::Back, Modifiers::NONE));
    let retry = harness
        .model
        .inputs_wanted(false)
        .expect("listened to here");
    assert_ne!(retry, first, "nouvelle tentative");
    assert_eq!(
        retry.list.push_to_talk,
        Some(InputBinding::Mouse(MouseButton::Back))
    );
    harness.model.input_watched(Ok(()));
    assert_eq!(shortcuts(&harness).notice, None);
    open(&mut harness, SettingsTab::About);
    assert_eq!(
        harness.model.inputs_wanted(false),
        None,
        "outside the chain"
    );
}

/// F147: name, version, commit, build date, licence, repository,
/// system and data folder.
#[test]
fn the_about_tab_shows_build_system_and_data_dir() {
    let mut harness = Harness::new();
    let info = AboutInfo {
        build: BuildInfo {
            version: "0.3.0-beta.1".to_owned(),
            commit: "abc1234".to_owned(),
            built_at: "2026-12-05 10:00 UTC".to_owned(),
        },
        system: SystemInfo {
            name: "Windows".to_owned(),
            version: Some("build 26100".to_owned()),
            arch: "x86_64".to_owned(),
        },
    };
    harness
        .model
        .set_about(info, PathBuf::from("/données/disvoice"));
    open(&mut harness, SettingsTab::About);
    let view = about(&harness);
    assert_eq!(
        (
            view.name.as_str(),
            view.version.as_str(),
            view.commit.as_str()
        ),
        ("Disvoice", "0.3.0-beta.1", "abc1234")
    );
    assert_eq!(view.built_at, "2026-12-05 10:00 UTC");
    assert_eq!(view.license, "AGPL-3.0-or-later");
    assert_eq!(view.repository, "https://github.com/smbpunt/disvoice");
    assert_eq!(view.system, "Windows build 26100 · x86_64");
    assert_eq!(view.data_dir, PathBuf::from("/données/disvoice"));
    assert_eq!(view.export.label, "Exporter les journaux");
    assert_eq!(view.export.status, ExportStatus::Idle);
    assert!(view.logs.is_none());
}

/// F148: the chosen folder goes to the engine with the servers (address,
/// nickname, state); only one export at a time; the written path or the error
/// is displayed under the button.
#[test]
fn an_export_is_requested_once_and_its_outcome_is_shown() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    open(&mut harness, SettingsTab::About);
    let commands = harness.intent(Intent::ExportLogs(PathBuf::from("/bureau")));
    let [Command::ExportLogs(request)] = commands.as_slice() else {
        panic!("export expected, got {commands:?}");
    };
    assert_eq!(request.dir, PathBuf::from("/bureau"));
    let server = &request.servers[0];
    assert_eq!(
        (server.address.as_str(), server.nickname.as_str()),
        ("serveur1.example.org:7443", "alice")
    );
    assert_eq!(server.status, "Connecté");
    assert_eq!(about(&harness).export.status, ExportStatus::Running);
    assert!(
        harness
            .intent(Intent::ExportLogs(PathBuf::from("/ailleurs")))
            .is_empty()
    );

    let archive = PathBuf::from("/bureau/disvoice-debug-20261205-100000.zip");
    // The outcome arrives while the "Audio et micro" tab is displayed:
    // it is displayed on returning to "About".
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    harness.model.logs_exported(Ok(archive.clone()));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::About));
    assert_eq!(
        about(&harness).export.status,
        ExportStatus::Written(archive.display().to_string())
    );
    harness.intent(Intent::ExportLogs(PathBuf::from("/lecture-seule")));
    harness.model.logs_exported(Err("accès refusé".to_owned()));
    assert_eq!(
        about(&harness).export.status,
        ExportStatus::Failed("Export impossible : accès refusé".to_owned())
    );
}

/// F149 and F64: one or two clicks on the version do nothing; the
/// third opens the log view (lines, filter), which stays open
/// from one tab to the next until the settings are left.
#[test]
fn a_triple_click_reveals_the_logs_until_the_settings_close() {
    let mut harness = Harness::new();
    open(&mut harness, SettingsTab::About);
    for clicks in [1, 2] {
        harness.intent(Intent::ClickVersion(clicks));
        assert!(about(&harness).logs.is_none(), "{clicks} clic(s)");
        assert!(!harness.model.wants_logs());
    }
    harness.intent(Intent::ClickVersion(3));
    assert!(harness.model.wants_logs());
    harness.model.logs_read(Ok(vec![
        "2026-11-28T10:00:00Z  INFO a: un".to_owned(),
        "2026-11-28T10:00:01Z  WARN a: deux".to_owned(),
    ]));
    let logs = about(&harness).logs.expect("journaux ouverts");
    assert_eq!(logs.lines[0].level, Some(LogLevel::Warn));
    assert!(
        logs.text()
            .starts_with("2026-11-28T10:00:00Z  INFO a: un\n")
    );
    harness.intent(Intent::FilterLogs(LogLevelFilter::Warn));
    assert_eq!(about(&harness).logs.expect("journaux").lines.len(), 1);

    // Reading impossible: the error is displayed, the lines read stay.
    harness.model.logs_read(Err("illisible".to_owned()));
    let logs = about(&harness).logs.expect("journaux");
    assert_eq!(logs.error.as_deref(), Some("illisible"));
    assert_eq!(logs.lines.len(), 1);

    // Other tab: no more reading, a line read in the meantime is
    // ignored; on return, the view is still there, read again from the end of the
    // file.
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Profile));
    assert!(!harness.model.wants_logs());
    harness.model.logs_read(Ok(vec!["perdue".to_owned()]));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::About));
    assert!(
        about(&harness)
            .logs
            .is_some_and(|logs| logs.lines.is_empty())
    );

    // Leaving the settings: hidden again.
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none() && !harness.model.wants_logs());
    open(&mut harness, SettingsTab::About);
    assert!(about(&harness).logs.is_none());
}
