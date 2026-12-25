//! Themes in the "Appearance" tab, as shown (F161, F494, F498, F500, F501,
//! F503, F504): the menu, the greyed themes, and what an import says.

use std::path::PathBuf;

use disvoice_theme::{BuiltIn, Theme};

use super::Harness;
use crate::app::command::Command;
use crate::app::intent::{Intent, SelectIntent, SettingsTab, ThemeIntent};
use crate::app::interface_prefs::{FixedBackdrop, ThemeChoice};
use crate::app::themes::import::ImportRefusal;
use crate::app::themes::library::ThemeFault;
use crate::app::themes::samples::{prepared, theme};
use crate::app::view::{
    AppearanceView, ModalView, SelectOptionView, SettingsView, ThemeNoticeTone, ThemeNoticeView,
    ThemeWarningView, ThemeWorkView,
};
use crate::i18n::{Lang, LanguageChoice};

fn opened() -> Harness {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    harness
}

fn tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => *view,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// What the tab says of the import or removal, in the displayed language.
fn notice(harness: &Harness) -> Option<ThemeNoticeView> {
    tab(harness).theme_work.notice(harness.view().lang)
}

fn labels(harness: &Harness) -> Vec<String> {
    let options = tab(harness).theme.options.into_iter();
    options.map(|option| option.label).collect()
}

fn option(harness: &Harness, label: &str) -> SelectOptionView {
    let mut options = tab(harness).theme.options.into_iter();
    let found = options.find(|option| option.label == label);
    found.unwrap_or_else(|| panic!("{label} not in the menu"))
}

/// Starts an import; returns its ticket.
fn choose_file(harness: &mut Harness) -> u64 {
    let import = ThemeIntent::Import(PathBuf::from("a.toml"));
    match harness.intent(Intent::Theme(import)).as_slice() {
        [Command::PrepareTheme { ticket, .. }] => *ticket,
        other => panic!("preparation expected, got {other:?}"),
    }
}

/// Imports a theme of a new name, which then applies.
fn import(harness: &mut Harness, name: &str) -> ThemeChoice {
    let theme = prepared(name, None);
    let ticket = choose_file(harness);
    harness.model.theme_prepared(ticket, Ok((*theme).clone()));
    harness.model.theme_saved(&theme, Ok(()));
    ThemeChoice::Imported(theme.id())
}

fn spoil(harness: &mut Harness, theme: ThemeChoice, fault: ThemeFault) {
    let ThemeChoice::Imported(id) = theme else {
        panic!("imported theme expected");
    };
    harness.model.theme_picture_read(id, Err(fault));
}

fn refuse(harness: &mut Harness, file: &str) -> ThemeNoticeView {
    let rejected = Theme::parse(file.as_bytes()).expect_err("a refused theme");
    let ticket = choose_file(harness);
    let refusal = ImportRefusal::Invalid(rejected);
    harness.model.theme_prepared(ticket, Err(refusal));
    notice(harness).expect("a refusal is said")
}

/// F494, F161: "System", the five themes of Disvoice, then the imported ones
/// by name.
#[test]
fn the_menu_has_the_system_then_disvoice_then_the_imported() {
    let mut harness = opened();
    let permanent = [
        "Système",
        "Clair",
        "Sombre",
        "Néon",
        "Noir et rouge",
        "Lignes de lumière",
    ];
    assert_eq!(labels(&harness), permanent);
    assert_eq!(tab(&harness).theme.title, "Thème");
    for name in ["Zinc", "aube", "Bleu"] {
        import(&mut harness, name);
    }
    let shown = labels(&harness);
    assert_eq!(shown[..6], permanent);
    assert_eq!(shown[6..], ["aube", "Bleu", "Zinc"]);
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    let english = ["System", "Light", "Dark", "Neon", "Black and Red"];
    assert_eq!(labels(&harness)[..5], english);
}

/// F494: a theme of the menu applies at once, is saved, and is then the one
/// shown and ticked; there is one of them, an imported one or not.
#[test]
fn a_theme_of_the_menu_applies_at_once() {
    let mut harness = opened();
    import(&mut harness, "Nuit");
    assert_eq!(tab(&harness).theme.value, "Nuit");
    for (label, theme) in [("Noir et rouge", "Black and Red"), ("Nuit", "Nuit")] {
        let opening = tab(&harness).theme.opening().expect("themes to choose");
        harness.intent(opening);
        let options = tab(&harness).theme.options;
        let place = options.iter().position(|option| option.label == label);
        let choose = SelectIntent::Choose(place.expect("in the menu"));
        let commands = harness.intent(Intent::Select(choose));
        assert!(matches!(commands[..], [Command::SaveInterface(_)]));
        assert_eq!(harness.view().theme.name.as_str(), theme);
        let shown = tab(&harness).theme;
        let ticked = shown.options.iter().filter(|option| option.chosen);
        let ticked: Vec<_> = ticked.map(|option| option.label.as_str()).collect();
        assert_eq!((shown.value.as_str(), ticked), (label, vec![label]));
        assert_eq!(tab(&harness).theme_problem, None);
    }
}

/// F504: a theme that cannot be read stays in the menu, greyed with its
/// reason; neither the pointer, a click nor the keyboard chooses it.
#[test]
fn an_unreadable_theme_is_greyed_with_its_reason() {
    let mut harness = opened();
    let night = import(&mut harness, "Nuit");
    import(&mut harness, "Orage");
    spoil(&mut harness, night, ThemeFault::Damaged);
    assert_eq!(
        option(&harness, "Nuit").intent,
        Err("Fichier abîmé".to_owned())
    );
    assert!(option(&harness, "Orage").intent.is_ok());
    let listed = tab(&harness).imported;
    let sentence = listed[0].problem(Lang::Fr).expect("why, in full");
    assert!(sentence.contains("abîmé ou illisible"), "{sentence}");
    assert_eq!(listed[1].problem(Lang::Fr), None);

    harness.intent(Intent::SetTheme(ThemeChoice::LightLines));
    let opening = tab(&harness).theme.opening().expect("themes to choose");
    harness.intent(opening);
    let highlighted = |harness: &Harness| tab(harness).theme.open.expect("open").highlighted;
    for action in [SelectIntent::Highlight(6), SelectIntent::Choose(6)] {
        let commands = harness.intent(Intent::Select(action));
        assert!(commands.is_empty());
        assert_eq!(highlighted(&harness), Some(5), "the list stays open");
    }
    harness.intent(Intent::Select(SelectIntent::Next));
    assert_eq!(highlighted(&harness), Some(7), "the arrows step over it");
    harness.intent(Intent::Select(SelectIntent::Previous));
    assert_eq!(highlighted(&harness), Some(5));
    assert_eq!(harness.model.interface.theme, ThemeChoice::LightLines);
}

/// F504: chosen, an unreadable theme stays shown as the choice, "System"
/// applies, and the tab says why; Enter does not choose it again.
#[test]
fn a_chosen_theme_that_cannot_be_read_says_so() {
    let mut harness = opened();
    let night = import(&mut harness, "Nuit");
    spoil(&mut harness, night, ThemeFault::NewerFormat);
    assert_eq!(*harness.view().theme, BuiltIn::Dark.theme().unwrap());
    let shown = tab(&harness);
    assert_eq!(shown.theme.value, "Nuit");
    let why = shown.theme_problem.expect("a reason");
    assert!(why.contains("version plus récente"), "{why}");
    assert!(why.contains("« Système » s'applique"), "{why}");
    harness.intent(shown.theme.opening().expect("themes to choose"));
    let open = tab(&harness).theme.open.expect("open");
    assert_eq!(open.highlighted, None);
    assert!(
        harness
            .intent(Intent::Select(SelectIntent::Confirm))
            .is_empty()
    );
    assert_eq!(harness.model.interface.theme, night);
}

/// F504: the file of the chosen theme has gone from the folder: the menu does
/// not list it, and the tab says it.
#[test]
fn a_chosen_theme_whose_file_has_gone_says_so() {
    let mut harness = opened();
    let night = import(&mut harness, "Nuit");
    let mut later = opened();
    later.model.interface.theme = night;
    let shown = tab(&later);
    assert_eq!(shown.theme.value, "Thème importé");
    assert!(shown.theme.options.iter().all(|option| !option.chosen));
    let why = shown.theme_problem.expect("a reason");
    assert!(why.starts_with("Ce thème n'est plus"), "{why}");
}

/// F500: every problem with its line, its key and its sentence, 50 at most and
/// the others counted.
#[test]
fn a_refused_file_lists_its_problems() {
    let mut harness = opened();
    let file = theme("Nuit", None).replace("faint = \"#989CAC\"", "faint = \"gris\"");
    let line = file.lines().position(|line| line == "faint = \"gris\"");
    let line = line.expect("the line changed") + 1;
    let refused = refuse(&mut harness, &file);
    assert_eq!(refused.tone, ThemeNoticeTone::Failure);
    assert!(refused.text.contains("rien n'a changé. 1 problème"));
    let [problem] = refused.lines.as_slice() else {
        panic!("one problem expected: {refused:?}");
    };
    assert_eq!(problem.place, format!("Ligne {line}, colors.faint"));
    assert!(problem.text.starts_with("Couleur mal écrite."));
    assert_eq!((refused.more, refused.accept), (None, None));
    assert_eq!(refused.dismiss.as_deref(), Some("Fermer"));

    let many = refuse(&mut harness, "format = 1\nname = \"Nuit\"\n[colors]\n");
    assert_eq!(many.lines.len(), 50);
    let more = many.more.expect("the others counted");
    let total = Theme::parse(b"format = 1\nname = \"Nuit\"\n[colors]\n").unwrap_err();
    assert!(total.more() > 1);
    assert_eq!(more, format!("Et {} autres problèmes.", total.more()));
    let count = format!("{} problèmes à corriger", 50 + total.more());
    assert!(many.text.contains(&count), "{}", many.text);
    harness.intent(Intent::Theme(ThemeIntent::Dismiss));
    assert_eq!(notice(&harness), None);
}

/// F503, F504: an import in progress has no button; a question has a "yes"
/// that does what it says, and a "no".
#[test]
fn a_question_has_its_two_answers() {
    let mut harness = opened();
    import(&mut harness, "Nuit");
    let ticket = choose_file(&mut harness);
    let busy = notice(&harness).expect("an import is said");
    assert_eq!((busy.accept, busy.dismiss), (None, None));
    let other = prepared("NUIT", None);
    harness.model.theme_prepared(ticket, Ok((*other).clone()));
    let asked = notice(&harness).expect("a question");
    assert!(asked.text.contains("« NUIT »"), "{}", asked.text);
    let accept = asked.accept.expect("yes");
    assert_eq!(
        (accept.label.as_str(), accept.removes),
        ("Remplacer", false)
    );
    assert_eq!(accept.intent, Intent::Theme(ThemeIntent::ConfirmReplace));
    assert_eq!(asked.dismiss.as_deref(), Some("Annuler"));

    harness.intent(Intent::Theme(ThemeIntent::Dismiss));
    harness.intent(tab(&harness).imported[0].remove.clone());
    let accept = notice(&harness).expect("a question").accept.expect("yes");
    assert_eq!((accept.label.as_str(), accept.removes), ("Retirer", true));
    let commands = harness.intent(accept.intent);
    assert!(matches!(commands[..], [Command::ForgetTheme(_)]));
}

/// F501: the texts that are hard to read are listed, without the tone of a
/// failure.
#[test]
fn the_warnings_of_an_import_are_listed() {
    let imported = ThemeWorkView::Imported {
        name: Some("Nuit".to_owned()),
        warnings: vec![ThemeWarningView {
            text: "colors.faint".to_owned(),
            on: "colors.card".to_owned(),
            tenths: 31,
        }],
    };
    let said = imported.notice(Lang::Fr).expect("a report");
    assert_eq!(said.tone, ThemeNoticeTone::Plain);
    assert!(
        said.text
            .starts_with("« Nuit » est importé et appliqué. Un texte")
    );
    assert_eq!(said.lines[0].place, "colors.faint");
    assert!(said.lines[0].text.contains("3,1"));
}

/// F494: a name comes from a stranger: whole in the menu, which cuts it on
/// screen, cut in a sentence.
#[test]
fn a_long_name_is_cut_in_a_sentence() {
    let mut harness = opened();
    let name = "é".repeat(64);
    import(&mut harness, &name);
    assert_eq!(tab(&harness).theme.value, name);
    let short = format!("« {}… »", "é".repeat(31));
    let said = notice(&harness).expect("a report").text;
    assert!(said.contains(&short), "{said}");
    harness.intent(tab(&harness).imported[0].remove.clone());
    let asked = notice(&harness).expect("a question").text;
    assert!(asked.contains(&short), "{asked}");
}

/// F498: "Fixed backdrop", unticked by default, in the tab.
#[test]
fn the_backdrop_is_fixed_from_the_tab() {
    let mut harness = opened();
    let shown = tab(&harness).fixed_backdrop;
    assert_eq!((shown.label.as_str(), shown.on), ("Fond fixe", false));
    let commands = harness.intent(shown.intent);
    let [Command::SaveInterface(prefs)] = commands.as_slice() else {
        panic!("saved: {commands:?}");
    };
    assert_eq!(prefs.fixed_backdrop, FixedBackdrop::On);
    assert!(tab(&harness).fixed_backdrop.on);
    assert_eq!(harness.view().backdrop.fixed, FixedBackdrop::On);
}

/// F494: the preview is on this tab only.
#[test]
fn only_the_appearance_tab_previews_the_theme() {
    let mut harness = opened();
    assert!(harness.view().previews_theme());
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert!(!harness.view().previews_theme());
    harness.intent(Intent::Cancel);
    assert!(!harness.view().previews_theme());
}
