//! Imported themes in the model (F500 to F504): what is asked, refused,
//! applied, kept.

use std::path::PathBuf;
use std::sync::Arc;

use disvoice_theme::{BuiltIn, Theme};

use super::Harness;
use super::gesture_lines::press_twice;
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab, ThemeIntent};
use crate::app::interface_prefs::ThemeChoice;
use crate::app::themes::import::{ImportRefusal, PreparedTheme};
use crate::app::themes::library::{MAX_IMPORTED, ThemeFault};
use crate::app::themes::samples::prepared;
use crate::app::view::{AppearanceView, ModalView, SettingsView, ThemeWorkView};

/// Harness on the "Appearance" tab.
pub(super) fn opened() -> Harness {
    let mut harness = Harness::new();
    open(&mut harness);
    harness
}

fn open(harness: &mut Harness) {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
}

/// The tab with an imported theme, the report of its import closed.
pub(super) fn with_a_theme() -> Harness {
    let mut harness = opened();
    import(&mut harness, &prepared("Nuit", None));
    send(&mut harness, ThemeIntent::Dismiss);
    harness
}

pub(super) fn tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => *view,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

fn send(harness: &mut Harness, action: ThemeIntent) -> Vec<Command> {
    harness.intent(Intent::Theme(action))
}

/// Chooses a file; returns the ticket its preparation goes under.
fn choose_file(harness: &mut Harness) -> u64 {
    let path = PathBuf::from("nuit.toml");
    let commands = send(harness, ThemeIntent::Import(path.clone()));
    match commands.as_slice() {
        [Command::PrepareTheme { ticket, path: read }] if *read == path => *ticket,
        other => panic!("preparation expected, got {other:?}"),
    }
}

fn written(commands: &[Command]) -> Arc<PreparedTheme> {
    match commands {
        [Command::SaveTheme(theme)] => Arc::clone(theme),
        other => panic!("theme to write expected, got {other:?}"),
    }
}

/// Imports a theme of a new name, the disk accepting it.
fn import(harness: &mut Harness, theme: &Arc<PreparedTheme>) -> Vec<Command> {
    let ticket = choose_file(harness);
    let commands = prepared_as(harness, ticket, theme);
    harness.model.theme_saved(&written(&commands), Ok(()))
}

fn prepared_as(harness: &mut Harness, ticket: u64, theme: &Arc<PreparedTheme>) -> Vec<Command> {
    let theme = PreparedTheme::clone(theme);
    harness.model.theme_prepared(ticket, Ok(theme))
}

fn names(harness: &Harness) -> Vec<Option<String>> {
    let themes = tab(harness).imported.into_iter();
    themes.map(|theme| theme.name).collect()
}

fn assert_applied(harness: &Harness, name: &str) {
    assert_eq!(harness.view().theme.name.as_str(), name);
}

/// F503: a theme imported joins the menu, applies and is saved as the choice,
/// with its image.
#[test]
fn an_imported_theme_joins_the_menu_and_applies() {
    let mut harness = opened();
    let theme = prepared("Nuit", Some("a.png"));
    let ticket = choose_file(&mut harness);
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Importing);
    let commands = prepared_as(&mut harness, ticket, &theme);
    let to_write = written(&commands);
    assert!(names(&harness).is_empty(), "nothing before it is written");
    let commands = harness.model.theme_saved(&to_write, Ok(()));
    let [Command::SaveInterface(prefs)] = commands.as_slice() else {
        panic!("choice saved, nothing read again: {commands:?}");
    };
    assert_eq!(prefs.theme, ThemeChoice::Imported(theme.id()));
    assert_applied(&harness, "Nuit");
    assert!(harness.view().backdrop.picture.is_some());
    let shown = tab(&harness);
    assert!(shown.imported[0].selected);
    assert!(shown.theme.options[..6].iter().all(|theme| !theme.chosen));
    let expected = ThemeWorkView::Imported {
        name: Some("Nuit".to_owned()),
        warnings: Vec::new(),
    };
    assert_eq!(shown.theme_work, expected);
    send(&mut harness, ThemeIntent::Dismiss);
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Idle);
}

/// F501: another theme chosen, the report of the import is out of date.
#[test]
fn the_report_of_an_import_goes_with_its_theme() {
    let mut harness = opened();
    import(&mut harness, &prepared("Nuit", None));
    harness.intent(Intent::SetTheme(ThemeChoice::Light));
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Idle);
}

/// F500: the file picker answers whatever has opened or closed since.
#[test]
fn a_file_chosen_is_imported_whatever_has_opened_since() {
    let mut harness = Harness::new();
    let ticket = choose_file(&mut harness);
    harness.intent(Intent::OpenAddServer);
    assert_ne!(choose_file(&mut harness), ticket);
}

/// F500, F503: a file refused, or a disk that refuses, changes nothing but
/// what is said.
#[test]
fn a_refused_import_changes_nothing() {
    let mut harness = opened();
    import(&mut harness, &prepared("Nuit", Some("a.png")));
    let before = harness.view();
    let rejected = ImportRefusal::Invalid(Theme::parse(b"format = 1").unwrap_err());
    let ticket = choose_file(&mut harness);
    let commands = harness.model.theme_prepared(ticket, Err(rejected.clone()));
    assert!(commands.is_empty());
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Refused(rejected));

    let ticket = choose_file(&mut harness);
    prepared_as(&mut harness, ticket, &prepared("Nuit", None));
    let commands = send(&mut harness, ThemeIntent::ConfirmReplace);
    let full = "No space left on device".to_owned();
    let commands = harness
        .model
        .theme_saved(&written(&commands), Err(full.clone()));
    assert!(commands.is_empty());
    let refused = ThemeWorkView::Refused(ImportRefusal::NotKept(full));
    assert_eq!(tab(&harness).theme_work, refused);
    let after = harness.view();
    assert_eq!(after.theme, before.theme);
    assert_eq!(after.backdrop, before.backdrop, "the same image in memory");
    assert_eq!(names(&harness), [Some("Nuit".to_owned())]);
}

/// F503: another theme of the same name waits for the answer; given up, by a
/// button or by Escape, nothing changes; accepted, it takes the place.
#[test]
fn a_theme_of_the_same_name_is_replaced_only_once_confirmed() {
    let mut harness = opened();
    import(&mut harness, &prepared("Nuit", None));
    let new = prepared("NUIT", Some("a.png"));
    let before = harness.view().theme;
    for give_up in [Intent::Theme(ThemeIntent::Dismiss), Intent::Cancel] {
        let ticket = choose_file(&mut harness);
        assert!(prepared_as(&mut harness, ticket, &new).is_empty());
        let asked = ThemeWorkView::AskReplace {
            name: "NUIT".to_owned(),
        };
        assert_eq!(tab(&harness).theme_work, asked);
        harness.intent(give_up);
        assert_eq!(tab(&harness).theme_work, ThemeWorkView::Idle);
        assert!(send(&mut harness, ThemeIntent::ConfirmReplace).is_empty());
        assert_eq!(harness.view().theme, before);
    }
    let ticket = choose_file(&mut harness);
    prepared_as(&mut harness, ticket, &new);
    let commands = send(&mut harness, ThemeIntent::ConfirmReplace);
    let commands = harness.model.theme_saved(&written(&commands), Ok(()));
    assert!(commands.is_empty(), "still the same choice: {commands:?}");
    assert_eq!(names(&harness), [Some("NUIT".to_owned())]);
    assert_applied(&harness, "NUIT");
    assert!(harness.view().backdrop.picture.is_some());
}

/// F503, X16: the same theme again asks nothing, applies, and its image stays
/// the same one in memory; so does that of a theme whose colors alone change.
#[test]
fn the_same_theme_again_asks_nothing() {
    let mut harness = opened();
    let theme = prepared("Nuit", Some("a.png"));
    import(&mut harness, &theme);
    let picture = harness.view().backdrop;
    import(&mut harness, &prepared("Nuit", Some("a.png")));
    assert_eq!(harness.view().backdrop, picture);
    assert_eq!(names(&harness).len(), 1);

    let ticket = choose_file(&mut harness);
    // Another name to the eye, the same image.
    assert!(prepared_as(&mut harness, ticket, &prepared("nuit", Some("a.png"))).is_empty());
    let commands = send(&mut harness, ThemeIntent::ConfirmReplace);
    harness.model.theme_saved(&written(&commands), Ok(()));
    assert_applied(&harness, "nuit");
    assert_eq!(harness.view().backdrop, picture);
}

/// F503: the 33rd theme is refused, not the replacement of one of the 32.
#[test]
fn a_33rd_theme_is_refused() {
    let mut harness = opened();
    for rank in 0..MAX_IMPORTED {
        import(&mut harness, &prepared(&format!("Nuit {rank}"), None));
    }
    let ticket = choose_file(&mut harness);
    let extra = prepared("Jour", None);
    assert!(prepared_as(&mut harness, ticket, &extra).is_empty());
    let full = ThemeWorkView::Refused(ImportRefusal::Full);
    assert_eq!(tab(&harness).theme_work, full);
    assert_eq!(names(&harness).len(), MAX_IMPORTED);
    let ticket = choose_file(&mut harness);
    prepared_as(&mut harness, ticket, &prepared("Nuit 3", Some("a.png")));
    let asked = tab(&harness).theme_work;
    assert!(matches!(asked, ThemeWorkView::AskReplace { .. }));
}

/// F504, F569: a theme goes at the second press; chosen, "System" takes its place.
/// Refused by the disk, it stays.
#[test]
fn a_theme_is_removed_once_confirmed() {
    let mut harness = opened();
    let (night, day) = (prepared("Nuit", Some("a.png")), prepared("Jour", None));
    import(&mut harness, &day);
    import(&mut harness, &night);
    let remove = tab(&harness).imported[1].remove.clone().expect("a trash");
    assert_eq!(
        remove.hint,
        "Retirer « Nuit ». Le fichier que vous aviez importé n'est pas effacé."
    );

    let mut confirm = |result: Result<(), String>| {
        let commands = press_twice(&mut harness, &remove);
        assert!(matches!(commands.as_slice(), [Command::ForgetTheme(id)] if *id == night.id()));
        let commands = harness.model.theme_forgotten(night.id(), result);
        (commands, tab(&harness), harness.view())
    };
    let (commands, shown, view) = confirm(Err("read only".to_owned()));
    assert!(commands.is_empty());
    let kept = ThemeWorkView::NotRemoved("read only".to_owned());
    assert_eq!((shown.theme_work, shown.imported.len()), (kept, 2));
    assert_eq!(view.theme.name.as_str(), "Nuit");

    let (commands, shown, view) = confirm(Ok(()));
    let [Command::SaveInterface(prefs)] = commands.as_slice() else {
        panic!("choice saved: {commands:?}");
    };
    assert_eq!(prefs.theme, ThemeChoice::System);
    assert_eq!(shown.imported.len(), 1);
    assert_eq!(*view.theme, BuiltIn::Dark.theme().unwrap());
    assert_eq!(view.backdrop.picture, None);

    // One that is not chosen changes nothing else.
    let remove = tab(&harness).imported[0].remove.clone().expect("a trash");
    press_twice(&mut harness, &remove);
    assert!(harness.model.theme_forgotten(day.id(), Ok(())).is_empty());
}

/// F502, X16: only the image of the chosen theme is in memory; that of another
/// is read when it is chosen. If its file is damaged since, "System" applies,
/// the choice is kept, and the theme says why (F504).
#[test]
fn the_image_of_a_theme_is_read_when_it_is_chosen() {
    let mut harness = opened();
    let (night, day) = (
        prepared("Nuit", Some("a.png")),
        prepared("Jour", Some("a.png")),
    );
    import(&mut harness, &night);
    import(&mut harness, &day);
    let choose = |harness: &mut Harness| {
        harness.intent(Intent::SetTheme(ThemeChoice::System));
        assert_eq!(harness.view().backdrop.picture, None);
        let intent = tab(harness).imported[1].choose.clone();
        let commands = harness.intent(intent.unwrap());
        assert!(matches!(
            commands.as_slice(),
            [Command::SaveInterface(_), Command::ReadThemePicture(id)] if *id == night.id()
        ));
    };
    choose(&mut harness);
    let picture = night.picture.clone().unwrap();
    harness
        .model
        .theme_picture_read(night.id(), Ok(picture.clone()));
    assert_eq!(harness.view().backdrop.picture, Some(picture));

    choose(&mut harness);
    harness
        .model
        .theme_picture_read(night.id(), Err(ThemeFault::Damaged));
    assert_eq!(*harness.view().theme, BuiltIn::Dark.theme().unwrap());
    assert_eq!(
        harness.model.interface.theme,
        ThemeChoice::Imported(night.id())
    );
    let shown = tab(&harness).imported.remove(1);
    assert!(shown.selected);
    assert_eq!(shown.choose, Err(ThemeFault::Damaged));
    harness.intent(Intent::SetTheme(ThemeChoice::Light));
    let refused = harness.intent(Intent::SetTheme(ThemeChoice::Imported(night.id())));
    assert!(refused.is_empty(), "cannot be chosen any more");
    assert_eq!(harness.model.interface.theme, ThemeChoice::Light);
}

/// An import goes on when the tab is left, and applies; a question it asks
/// waits there. What the tab had already said is gone on return, and a file
/// chosen since makes the former one forgotten.
#[test]
fn an_import_outlives_the_tab() {
    let mut harness = opened();
    let former = choose_file(&mut harness);
    let ticket = choose_file(&mut harness);
    let theme = prepared("Nuit", None);
    assert!(prepared_as(&mut harness, former, &theme).is_empty());
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Importing);
    harness.intent(Intent::Cancel);
    let commands = prepared_as(&mut harness, ticket, &theme);
    harness.model.theme_saved(&written(&commands), Ok(()));
    assert_applied(&harness, "Nuit");

    open(&mut harness);
    let said = tab(&harness).theme_work;
    assert!(matches!(said, ThemeWorkView::Imported { .. }));
    let ticket = choose_file(&mut harness);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    prepared_as(&mut harness, ticket, &prepared("Nuit", Some("a.png")));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let asked = tab(&harness).theme_work;
    assert!(matches!(asked, ThemeWorkView::AskReplace { .. }));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    assert_eq!(tab(&harness).theme_work, ThemeWorkView::Idle);
}
