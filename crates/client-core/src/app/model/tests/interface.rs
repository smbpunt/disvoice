//! "Appearance" tab (F161, F162, F186): theme and language chosen,
//! saved, applied right away; the system language and appearance
//! followed as long as "System" is chosen; model texts
//! in the displayed language (F187, F188).

use crate::state::Role;
use disvoice_theme::BuiltIn;

use super::Harness;
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::{Appearance, InterfacePrefs, ThemeChoice};
use crate::app::view::{AppearanceView, ModalView, SettingsView};
use crate::i18n::{Lang, LanguageChoice};

fn appearance_tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => *view,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

fn open_appearance(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
}

fn saved(commands: &[Command]) -> Option<InterfacePrefs> {
    match commands {
        [Command::SaveInterface(prefs)] => Some(prefs.clone()),
        _ => None,
    }
}

/// F186: "System" follows the system language, given at launch; a
/// choice wins and is saved; the system no longer changes it.
#[test]
fn the_language_follows_the_system_until_chosen() {
    let mut harness = Harness::new();
    assert_eq!(harness.view().lang, Lang::Fr);
    harness.model.system_language("en-US");
    assert_eq!(harness.view().lang, Lang::En);
    let commands = harness.intent(Intent::SetLanguage(LanguageChoice::Fr));
    let prefs = saved(&commands).expect("interface settings saved");
    assert_eq!(prefs.language, LanguageChoice::Fr);
    assert_eq!(harness.view().lang, Lang::Fr);
    harness.model.system_language("de-DE");
    assert_eq!(harness.view().lang, Lang::Fr);
    assert!(
        harness
            .intent(Intent::SetLanguage(LanguageChoice::Fr))
            .is_empty(),
        "same choice: nothing to save"
    );
}

/// F161, F162, F493: the theme published by the model, compared to its file.
fn assert_shown(harness: &Harness, theme: BuiltIn) {
    assert_eq!(*harness.view().theme, theme.theme().unwrap(), "{theme:?}");
}

/// F161, F162: "System" follows the system appearance and its
/// changes; "Light" or "Dark" win and are saved.
#[test]
fn the_theme_follows_the_system_until_chosen() {
    let mut harness = Harness::new();
    assert_shown(&harness, BuiltIn::Dark);
    harness.intent(Intent::SystemAppearance(Appearance::Light));
    assert_shown(&harness, BuiltIn::Light);
    let commands = harness.intent(Intent::SetTheme(ThemeChoice::Dark));
    let prefs = saved(&commands).expect("interface settings saved");
    assert_eq!(prefs.theme, ThemeChoice::Dark);
    assert_shown(&harness, BuiltIn::Dark);
    harness.intent(Intent::SystemAppearance(Appearance::Light));
    assert_shown(&harness, BuiltIn::Dark);
    harness.intent(Intent::SetTheme(ThemeChoice::System));
    assert_shown(&harness, BuiltIn::Light);
    harness.intent(Intent::SystemAppearance(Appearance::Dark));
    assert_shown(&harness, BuiltIn::Dark);
}

/// F162: the system appearance is given at launch; with
/// "System", the first view is already light on light, without going through
/// the default dark.
#[test]
fn the_first_view_uses_the_launch_appearance() {
    let mut harness = Harness::new();
    let prefs = InterfacePrefs::default();
    assert_eq!(prefs.theme, ThemeChoice::System);
    harness
        .model
        .set_interface(prefs, "fr-FR", Appearance::Light);
    assert_shown(&harness, BuiltIn::Light);
}

/// F493, F494: a theme kept in the file applies from the first view, and the
/// menu ticks it alone.
#[test]
fn a_theme_kept_in_the_file_applies_at_launch() {
    let mut harness = Harness::new();
    let prefs = InterfacePrefs {
        theme: ThemeChoice::Neon,
        ..InterfacePrefs::default()
    };
    harness
        .model
        .set_interface(prefs, "fr-FR", Appearance::Light);
    assert_shown(&harness, BuiltIn::Neon);
    open_appearance(&mut harness);
    let tab = appearance_tab(&harness);
    assert_eq!(tab.theme.options.len(), 6);
    let ticked = tab.theme.options.iter().filter(|theme| theme.chosen);
    let ticked: Vec<_> = ticked.map(|theme| theme.label.as_str()).collect();
    assert_eq!((tab.theme.value.as_str(), ticked), ("Néon", vec!["Néon"]));
}

/// F161, F186: the tab shows "Theme" and "Language" with their choices,
/// the current choice marked; a click changes the choice.
#[test]
fn the_appearance_tab_shows_both_choices() {
    let mut harness = Harness::new();
    open_appearance(&mut harness);
    let tab = appearance_tab(&harness);
    assert_eq!(tab.title, "Apparence");
    assert_eq!(tab.theme.title, "Thème");
    assert_eq!(tab.language_title, "Langue");
    let labels = |options: &[crate::app::view::AppearanceOption]| {
        options
            .iter()
            .map(|option| (option.label.clone(), option.selected))
            .collect::<Vec<_>>()
    };
    let themes = |tab: &AppearanceView| {
        let options = tab.theme.options.iter();
        options
            .map(|option| (option.label.clone(), option.chosen))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        themes(&tab)[..3],
        [
            ("Système".to_owned(), true),
            ("Clair".to_owned(), false),
            ("Sombre".to_owned(), false)
        ]
    );
    assert_eq!(
        labels(&tab.languages),
        [
            ("Système".to_owned(), true),
            ("Français".to_owned(), false),
            ("English".to_owned(), false)
        ]
    );
    harness.intent(tab.theme.options[1].intent.clone().unwrap());
    assert!(appearance_tab(&harness).theme.options[1].chosen);
}

/// F187: changing language changes the view's texts right away,
/// without restarting: the open tab, its choices, the displayed server's members.
#[test]
fn switching_language_changes_the_view_without_restart() {
    const FRENCH: &str = "2 en ligne · 12 membres";
    const ENGLISH: &str = "2 online · 12 members";
    let mut harness = Harness::new();
    harness.connect(1, "Repaire", Role::Member);
    assert_eq!(harness.server_view().online, FRENCH);
    open_appearance(&mut harness);
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    let tab = appearance_tab(&harness);
    assert_eq!(tab.title, "Appearance");
    assert_eq!(tab.theme.title, "Theme");
    assert_eq!(tab.theme.options[1].label, "Light");
    assert_eq!(tab.languages[1].label, "Français");
    assert_eq!(
        SettingsTab::Audio.text(harness.view().lang),
        "Audio and mic"
    );
    harness.intent(Intent::Cancel);
    assert_eq!(harness.server_view().online, ENGLISH);
    harness.model.system_language("fr_CA.UTF-8");
    assert_eq!(harness.server_view().online, ENGLISH, "English choice kept");
    harness.intent(Intent::SetLanguage(LanguageChoice::System));
    assert_eq!(harness.server_view().online, FRENCH);
}

/// F188: a model message is written in the displayed language.
#[test]
fn model_messages_use_the_displayed_language() {
    let mut harness = Harness::new();
    harness.model.system_language("en-GB");
    harness.intent(Intent::OpenInvite("disvoice://tronqué".into()));
    let notice = harness
        .view()
        .said()
        .map(str::to_owned)
        .expect("link refused");
    assert!(notice.starts_with("Invalid invite link: "), "{notice}");
    harness.intent(Intent::SetLanguage(LanguageChoice::Fr));
    harness.intent(Intent::OpenInvite("disvoice://tronqué".into()));
    let notice = harness
        .view()
        .said()
        .map(str::to_owned)
        .expect("link refused");
    assert!(
        notice.starts_with("Lien d'invitation invalide : "),
        "{notice}"
    );
}
