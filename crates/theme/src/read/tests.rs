//! F513: a file made for an older format, on a table of keys made up for the
//! test.

use toml_edit::Document;

use super::section::Section;
use crate::color::{Color, Rgb};
use crate::problem::{Log, Problem, ProblemKind};
use crate::schema::{KeySpec, Kind};

const SHADOW: [KeySpec; 1] = [KeySpec::color("color")];

/// `text`, `ground` and `shadow` are there from the start; `old` left with
/// format 2, which brought `quote`, `halo` and `renamed`; format 3 brought
/// `quote_ink`.
const KEYS: [KeySpec; 8] = [
    KeySpec::color("text"),
    KeySpec::color("ground"),
    shadow("shadow", 1, None),
    KeySpec {
        removed_in: Some(2),
        ..KeySpec::color("old")
    },
    later("quote", 2, "text"),
    shadow("halo", 2, Some("shadow")),
    later("renamed", 2, "old"),
    later("quote_ink", 3, "quote"),
];

const fn later(name: &'static str, since: u32, takes: &'static str) -> KeySpec {
    KeySpec {
        since,
        takes: Some(takes),
        ..KeySpec::color(name)
    }
}

const fn shadow(name: &'static str, since: u32, takes: Option<&'static str>) -> KeySpec {
    KeySpec {
        kind: Kind::Table(&SHADOW),
        since,
        takes,
        ..KeySpec::color(name)
    }
}

const COLORS: [&str; 5] = ["text", "ground", "quote", "renamed", "quote_ink"];

/// Colors read from a file of a format, those of the two shadows last.
fn read(file: &str, format: u32) -> (Vec<Option<u32>>, Vec<Problem>) {
    let document = Document::parse(file).unwrap();
    let mut log = Log::new(file);
    let root = Section::root(document.as_table(), &KEYS, format, &mut log);
    let hex = |color: Option<Color>| color.map(|color| color.rgb.hex());
    let mut read: Vec<_> = COLORS
        .iter()
        .map(|name| hex(root.color(name, &mut log)))
        .collect();
    for name in ["shadow", "halo"] {
        let table = root.section(name, &mut log);
        read.push(table.and_then(|table| hex(table.color("color", &mut log))));
    }
    (read, log.problems)
}

fn problem(line: Option<u32>, key: &str, kind: ProblemKind) -> Problem {
    let key = key.to_owned();
    Problem { line, key, kind }
}

const FIRST: &str = "text = \"#000001\"\nground = \"#000002\"\nold = \"#000003\"\n\
                     shadow = { color = \"#000004\" }\n";

#[test]
fn a_key_added_since_takes_the_value_of_its_neighbor() {
    let (read, problems) = read(FIRST, 1);
    assert_eq!(problems, []);
    // `quote_ink` takes `quote`, which takes `text`; `renamed` takes a key
    // that has left.
    assert_eq!(read, [1, 2, 1, 3, 1, 4, 4].map(Some));
}

#[test]
fn a_key_removed_since_is_ignored_in_an_older_file_only() {
    let second = "text = \"#000001\"\nground = \"#000002\"\nquote = \"#000005\"\n\
                  renamed = \"#000006\"\nshadow = { color = \"#000004\" }\n\
                  halo = { color = \"#000007\" }\n";
    let (values, problems) = read(second, 2);
    assert_eq!(problems, []);
    assert_eq!(values, [1, 2, 5, 6, 5, 4, 7].map(Some));
    let (_, problems) = read(&format!("{second}old = \"#000003\"\n"), 2);
    assert_eq!(problems, [problem(Some(7), "old", ProblemKind::UnknownKey)]);
}

#[test]
fn a_key_of_a_later_format_is_unknown_to_an_older_file() {
    let (_, problems) = read(&format!("{FIRST}quote = \"#000005\"\n"), 1);
    assert_eq!(
        problems,
        [problem(Some(5), "quote", ProblemKind::UnknownKey)]
    );
}

#[test]
fn a_key_of_today_is_required_in_a_file_of_today() {
    let (_, problems) = read(FIRST, 3);
    let missing = |key| problem(None, key, ProblemKind::MissingKey);
    assert_eq!(
        problems,
        [
            problem(Some(3), "old", ProblemKind::UnknownKey),
            missing("quote"),
            missing("renamed"),
            missing("quote_ink"),
            missing("halo"),
        ]
    );
}

/// The problem of a value taken twice is told once, where it is written.
#[test]
fn a_wrong_value_taken_elsewhere_is_reported_once() {
    let file = "text = \"red\"\nold = 3\nshadow = { color = 1, x = 2 }\n";
    let (values, problems) = read(file, 1);
    assert_eq!(values, [None; 7]);
    let kinds: Vec<_> = problems.iter().map(|p| (p.line, p.key.as_str())).collect();
    assert_eq!(
        kinds,
        [
            (Some(1), "text"),
            (None, "ground"),
            (Some(2), "old"),
            (Some(3), "shadow.x"),
            (Some(3), "shadow.color"),
        ]
    );
}

#[test]
fn keys_that_take_from_each_other_do_not_loop() {
    const LOOP: [KeySpec; 2] = [later("a", 2, "b"), later("b", 2, "a")];
    let document = Document::parse("").unwrap();
    let mut log = Log::new("");
    let root = Section::root(document.as_table(), &LOOP, 1, &mut log);
    assert_eq!(root.color("a", &mut log), None);
}

/// The first key of the real format that comes later must say what it takes.
#[test]
fn every_later_key_takes_from_one_of_the_same_kind() {
    fn check(specs: &[KeySpec]) {
        for spec in specs {
            if let Kind::Table(keys) | Kind::Tables(keys, _) = spec.kind {
                check(keys);
            }
            assert!(spec.removed_in.is_none_or(|removed| removed > spec.since));
            if spec.since == 1 || spec.optional {
                continue;
            }
            let source = specs.iter().find(|other| Some(other.name) == spec.takes);
            let source = source.unwrap_or_else(|| panic!("{} takes nothing", spec.name));
            assert!(source.since < spec.since, "{}", spec.name);
            assert_eq!(
                std::mem::discriminant(&source.kind),
                std::mem::discriminant(&spec.kind),
                "{}",
                spec.name
            );
        }
    }
    check(&crate::schema::ROOT);
    check(&KEYS);
}

#[test]
fn black_is_not_read_from_nothing() {
    // `Colors` starts black before it is filled: a missing key must not
    // leave it so.
    let source = crate::BuiltIn::Neon
        .source()
        .replace("\"Neon\"", "\"Test\"");
    let file = source.replace("text = \"#ECEAE3\"\n", "");
    assert!(crate::Theme::parse(file.as_bytes()).is_err());
    let theme = crate::Theme::parse(source.as_bytes()).unwrap();
    assert_eq!(
        theme.colors.get(crate::ColorKey::Text).rgb,
        Rgb::new(0xEC, 0xEA, 0xE3)
    );
}
