//! Every sentence about a theme exists in both languages, and the French ones
//! are those `docs/THEMES.md` quotes (F500, F501, F504, F505).

use std::collections::HashSet;

use disvoice_theme::{ImageProblem, Problem, ProblemKind, Theme, ValueType};

use super::{ThemeLabel, ThemeText};
use crate::app::{ImportRefusal, ThemeFault, ThemeWarningView};
use crate::i18n::Lang;

const DOCUMENT: &str = include_str!("../../../../docs/THEMES.md");

/// One of each problem, with the values the format gives it.
fn problems() -> Vec<ProblemKind> {
    use ProblemKind as K;
    let mut all = vec![
        K::TooHeavy,
        K::Malformed,
        K::NewerFormat,
        K::MissingKey,
        K::UnknownKey,
        K::BadColor,
        K::NotOpaque,
        K::VeilTooLight { min: 30 },
        K::OutOfRange { min: -40, max: 20 },
        K::WrongCount { min: 0, max: 4 },
        K::WrongCount { min: 3, max: 3 },
        K::UnknownChoice {
            choices: &["geist", "geist_mono"],
        },
        K::StopsOutOfOrder,
        K::NameLength { max: 64 },
        K::InvisibleName,
        K::ReservedName,
        K::BadImageName,
    ];
    let types = [
        ValueType::Text,
        ValueType::Integer,
        ValueType::Table,
        ValueType::Tables,
    ];
    all.extend(types.map(|expected| K::WrongType { expected }));
    let images = [
        ImageProblem::Missing,
        ImageProblem::NotAnImage,
        ImageProblem::TooHeavy,
        ImageProblem::TooManyPixels,
    ];
    all.extend(images.map(K::Image));
    all
}

const FAULTS: [ThemeFault; 4] = [
    ThemeFault::Damaged,
    ThemeFault::TooHeavy,
    ThemeFault::NewerFormat,
    ThemeFault::TooMany,
];

fn refusals() -> Vec<ImportRefusal> {
    vec![
        ImportRefusal::Unreadable("gone".to_owned()),
        ImportRefusal::NotAFile,
        ImportRefusal::Invalid(Theme::parse(b"format = 9").unwrap_err()),
        ImportRefusal::Full,
        ImportRefusal::NotPrepared,
        ImportRefusal::NotKept("full".to_owned()),
    ]
}

/// The texts are whole sentences, all different, in one language as in the
/// other.
fn assert_told<'a>(texts: impl IntoIterator<Item = ThemeText<'a>>) {
    let mut seen = HashSet::new();
    let mut count = 0;
    for text in texts {
        for lang in [Lang::Fr, Lang::En] {
            let told = text.text(lang);
            assert!(told.len() > 5, "{text:?}: {told}");
            assert!(!told.contains("  "), "{told}");
            count += 1;
            assert!(seen.insert(told.clone()), "said twice: {told}");
        }
    }
    assert_eq!(seen.len(), count);
}

/// F500: each problem has its own sentence in both languages, with what to
/// respect.
#[test]
fn each_problem_has_its_sentence_in_both_languages() {
    let problems = problems();
    assert_told(problems.iter().map(ThemeText::Problem));
    let told = |kind, lang| ThemeText::Problem(&kind).text(lang);
    let range = ProblemKind::OutOfRange { min: -40, max: 20 };
    assert!(told(range.clone(), Lang::Fr).contains("entre -40 et 20"));
    assert!(told(range, Lang::En).contains("between -40 and 20"));
    let choices = &["geist", "geist_mono"];
    let word = ProblemKind::UnknownChoice { choices };
    assert!(told(word, Lang::Fr).ends_with(": geist, geist_mono."));
    let image = ProblemKind::Image(ImageProblem::TooHeavy);
    assert!(told(image, Lang::En).contains("8 MiB"));
}

/// F500, F503, F504: so do the refusals and the themes that cannot be read, in
/// the menu and in full.
#[test]
fn each_refusal_and_each_fault_has_its_sentence_in_both_languages() {
    let refusals = refusals();
    assert_told(refusals.iter().map(ThemeText::Refused));
    assert_told(FAULTS.map(ThemeText::Fault));
    assert_told(FAULTS.map(ThemeText::FaultInMenu));
}

/// F500: the line and the key, or what is known of them.
#[test]
fn a_problem_is_placed_by_its_line_and_its_key() {
    let place = |line, key: &str, lang| {
        let problem = Problem {
            line,
            key: key.to_owned(),
            kind: ProblemKind::MissingKey,
        };
        ThemeText::Place(&problem).text(lang)
    };
    let key = "colors.text";
    assert_eq!(place(Some(12), key, Lang::Fr), "Ligne 12, colors.text");
    assert_eq!(place(Some(12), key, Lang::En), "Line 12, colors.text");
    assert_eq!(place(Some(3), "", Lang::Fr), "Ligne 3");
    assert_eq!(place(None, "colors", Lang::Fr), "colors");
    assert_eq!(place(None, "", Lang::En), "The whole file");
}

/// F501: the contrast with a comma or a point, and the black around a video,
/// which has no key.
#[test]
fn a_warning_names_its_ground_and_its_contrast() {
    let warning = |on: &str| ThemeWarningView {
        text: "colors.faint".to_owned(),
        on: on.to_owned(),
        tenths: 44,
    };
    let card = warning("colors.card");
    let french = ThemeText::Warning(&card).text(Lang::Fr);
    assert!(french.contains("4,4 pour 1 sur colors.card"), "{french}");
    let english = ThemeText::Warning(&card).text(Lang::En);
    assert!(english.contains("4.4 to 1 on colors.card"), "{english}");
    let video = ThemeText::Warning(&warning("video")).text(Lang::Fr);
    assert!(video.contains("le noir autour d'une vidéo"), "{video}");
}

#[test]
fn the_counts_agree_with_their_noun() {
    let more = |count, lang| ThemeText::MoreProblems(count).text(lang);
    assert_eq!(more(1, Lang::Fr), "Et 1 autre problème.");
    assert_eq!(more(12, Lang::Fr), "Et 12 autres problèmes.");
    assert_eq!(more(1, Lang::En), "And 1 more problem.");
    let hard = |count| ThemeText::HardToRead(count).text(Lang::Fr);
    assert!(hard(1).starts_with("Un texte est difficile à lire."));
    assert!(hard(2).starts_with("2 textes sont difficiles à lire."));
}

/// F505: the document names the buttons and quotes the sentences as they are.
#[test]
fn the_documentation_quotes_what_the_client_says() {
    let problems = problems();
    let refusals = refusals();
    let sentences = problems.iter().map(ThemeText::Problem);
    let sentences = sentences.chain(FAULTS.map(ThemeText::Fault));
    let sentences = sentences.chain(FAULTS.map(ThemeText::FaultInMenu));
    for text in sentences {
        let text = text.text(Lang::Fr);
        assert!(DOCUMENT.contains(&text), "not in THEMES.md: {text}");
    }
    for refusal in refusals {
        let text = ThemeText::Refused(&refusal).text(Lang::Fr);
        // What the system says of it, between parentheses, is not known.
        let known = text.split(" (").next().unwrap_or_default();
        assert!(DOCUMENT.contains(known), "not in THEMES.md: {known}");
    }
    for label in [
        ThemeLabel::Import,
        ThemeLabel::ImportedTitle,
        ThemeLabel::FixedBackdrop,
        ThemeLabel::IgnoreServerThemes,
        ThemeLabel::Replace,
    ] {
        let quoted = format!("« {} »", label.text(Lang::Fr));
        assert!(DOCUMENT.contains(&quoted), "not in THEMES.md: {quoted}");
    }
}
