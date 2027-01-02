//! Options that a file does not write (F627): added with their comment and the
//! value of the database, everything else staying as it is, to the byte.

use toml_edit::{Document, Item};

use super::super::complete::{ConfigOption, absent_options, complete};
use super::super::document::ConfigDocument;
use super::super::parse::{Problem, parse};
use super::super::{DEFAULT_CONFIG, canonical};
use super::{FIXTURE, doc};

/// A file as its admin keeps it: every option, none at its starting value, and
/// notes, spaces and blank lines of its own.
pub(super) const ANNOTATED: &str = include_str!("annotated.toml");

/// Every option of the file.
pub(super) fn all_options() -> Vec<ConfigOption> {
    absent_options("config_version = 3\n").unwrap()
}

/// Section and key of an option.
pub(super) fn place(option: ConfigOption) -> (Option<String>, String) {
    let name = option.to_string();
    match name.split_once('.') {
        Some((section, key)) => (Some(section.to_owned()), key.to_owned()),
        None => (None, name),
    }
}

/// The text without the lines of an option; the notes around it stay.
pub(super) fn without(text: &str, option: ConfigOption) -> String {
    let toml = Document::parse(text).unwrap();
    let (section, key) = place(option);
    let table = match &section {
        Some(section) => toml.get(section).and_then(Item::as_table).unwrap(),
        None => toml.as_table(),
    };
    let (key, value) = table.get_key_value(&key).unwrap();
    let start = key.span().unwrap().start;
    let start = text[..start].rfind('\n').map_or(0, |end| end + 1);
    let end = value.span().unwrap().end;
    let end = text[end..].find('\n').map_or(text.len(), |at| end + at + 1);
    format!("{}{}", &text[..start], &text[end..])
}

/// The lines added to a text, which must be in one place, the rest the same.
pub(super) fn inserted<'a>(before: &str, after: &'a str) -> &'a str {
    let length = after.len().checked_sub(before.len()).expect("text removed");
    let place = (0..=before.len()).find(|at| {
        let same = before.as_bytes()[..*at] == after.as_bytes()[..*at];
        same && before.as_bytes()[*at..] == after.as_bytes()[at + length..]
    });
    let place = place.unwrap_or_else(|| panic!("more than one place changed:\n{after}"));
    &after[place..place + length]
}

/// Completes with everything that is absent, and checks what always holds: the
/// result reads strictly, and a second time adds nothing.
pub(super) fn completed(text: &str, state: &ConfigDocument) -> (String, Vec<String>) {
    let done = complete(text, &all_options(), state).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(parse(&done.text).as_ref(), Ok(&done.document));
    let again = complete(&done.text, &all_options(), state).unwrap();
    assert_eq!((again.text.as_str(), again.added.len()), (&*done.text, 0));
    let added = done.added.iter().map(ConfigOption::to_string);
    (done.text, added.collect())
}

/// F627: each option, taken out of a file annotated by hand, comes back with
/// its comment and the value of the database, which is not the starting one;
/// nothing else changes, whatever the ends of the lines and that of the file.
#[test]
fn each_option_taken_out_comes_back_as_the_database_has_it() {
    let state = doc(ANNOTATED);
    let windows = ANNOTATED.replace('\n', "\r\n");
    for text in [ANNOTATED, windows.as_str(), ANNOTATED.trim_end()] {
        for option in all_options() {
            let removed = without(text, option);
            assert_eq!(absent_options(&removed), Ok(vec![option]));
            assert_ne!(
                parse(&removed).as_ref(),
                Ok(&state),
                "{option}: start value"
            );
            let (after, added) = completed(&removed, &state);
            assert_eq!(added, [option.to_string()]);
            assert_eq!(doc(&after), state, "{option}");
            let lines = inserted(&removed, &after);
            assert!(lines.contains("# "), "{option} without comment: {lines}");
            let feeds = lines.matches('\n').count();
            let windows = text.contains('\r');
            let expected = if windows { feeds } else { 0 };
            assert_eq!(lines.matches("\r\n").count(), expected, "{option}");
        }
    }
}

/// F627: every option missing at once, sections included.
#[test]
fn a_file_with_nothing_but_its_blocks_is_completed() {
    let state = doc(ANNOTATED);
    let mut bare = ANNOTATED.to_owned();
    for option in all_options() {
        bare = without(&bare, option);
    }
    let (emptied, added) = completed(&bare, &state);
    assert_eq!(doc(&emptied), state);
    assert_eq!(added.len(), all_options().len());
    let mut headless = bare;
    for option in all_options() {
        if let Some(section) = place(option).0 {
            let header = |line: &&str| {
                let line = line.trim_start_matches(['[', ' ']);
                line.starts_with(&section)
            };
            let lines = headless.split_inclusive('\n');
            headless = lines.filter(|line| !header(line)).collect();
        }
    }
    let (after, _) = completed(&headless, &state);
    assert_eq!(doc(&after), state);
    assert_eq!(after.matches("[storage]\n").count(), 1);
}

/// F627: a value that the file writes is never touched, even if the database
/// has another one.
#[test]
fn what_the_file_writes_stays() {
    let text = ANNOTATED.replace("priority_attenuation_percent = 40\n", "");
    let state = ANNOTATED
        .replace("max_users = 12", "max_users = 99")
        .replace("alert_percent = 90", "alert_percent = 10")
        .replace("history = \"full\"", "history = \"since_join\"");
    let (after, added) = completed(&text, &doc(&state));
    assert_eq!(added, ["priority_attenuation_percent"]);
    assert_eq!(doc(&after), doc(ANNOTATED));
}

/// F627: what has no value is not written, and is not asked for again; the
/// comment of a new section names it.
#[test]
fn an_option_without_value_is_only_named_by_its_section() {
    let state = doc(FIXTURE);
    let (after, added) = completed(FIXTURE, &state);
    assert_eq!(doc(&after), state);
    let absent = absent_options(&after).unwrap();
    let absent: Vec<String> = absent.iter().map(ConfigOption::to_string).collect();
    let valueless = [
        "network.public_audio_address",
        "storage.total_quota_mb",
        "storage.member_quota_mb",
        "playback.companion_key",
    ];
    assert_eq!(absent, valueless);
    assert!(
        valueless
            .iter()
            .all(|name| !added.contains(&(*name).to_owned()))
    );
    for key in [
        "total_quota_mb = …",
        "member_quota_mb = …",
        "companion_key = ",
    ] {
        assert!(after.contains(key), "{key}\n{after}");
    }
}

/// F627: the channels and the categories follow what is above for what they do
/// not write: nothing is added to them.
#[test]
fn channels_and_categories_are_left_alone() {
    let state = doc(FIXTURE);
    let (after, added) = completed(FIXTURE, &state);
    assert!(added.iter().any(|name| name == "storage.max_file_mb"));
    let blocks = &FIXTURE[FIXTURE.find("# L'accueil.").unwrap()..];
    assert!(after.contains(blocks), "{after}");
    assert_eq!(doc(&after).channels(), state.channels());
    assert_eq!(doc(&after).categories(), state.categories());
}

/// F627, F628: only the options asked for are added; a line of `[defaults]`
/// that is not one of them is still required.
#[test]
fn an_option_not_asked_for_stays_absent() {
    let state = doc(ANNOTATED);
    let option = |name: &str| {
        let mut all = all_options().into_iter();
        all.find(|option| option.to_string() == name).unwrap()
    };
    let (photos, view, launch) = (
        option("profile.photos"),
        option("defaults.view"),
        option("defaults.launch"),
    );
    let text = without(&without(ANNOTATED, photos), launch);
    let done = complete(&text, &[launch], &state).unwrap();
    assert_eq!(done.added, [launch]);
    assert_eq!(absent_options(&done.text), Ok(vec![photos]));
    let closed = without(&text, view);
    let error = complete(&closed, &[launch, photos], &state).unwrap_err();
    assert!(error.to_string().contains("« view » manquant"), "{error}");
    let strict = parse(&closed).unwrap_err();
    assert_eq!(strict.problem, Problem::MissingField("view"));
}

/// F627: the provided file lacks nothing that has a value.
#[test]
fn the_provided_file_is_complete() {
    let state = doc(DEFAULT_CONFIG);
    let (after, added) = completed(DEFAULT_CONFIG, &state);
    assert_eq!((after.as_str(), added.len()), (DEFAULT_CONFIG, 0));
    let (_, added) = completed(&canonical(&state), &state);
    assert!(added.is_empty(), "{added:?}");
}
