//! F499, F502: each key absent, unknown or badly written, and each bound.

mod common;

use common::{imported, problems};
use disvoice_theme::{BuiltIn, Problem, ProblemKind, Theme, ValueType, format_outline};
use toml_edit::{DocumentMut, Item, Value};

/// Keys of the format: path, with the first of each list, and description.
fn keys() -> Vec<(String, String)> {
    let outline = format_outline();
    let split = |line: &str| {
        let (path, kind) = line.split_once(": ").unwrap();
        let path = path.replace("blobs.", "blobs[1].");
        (path.replace("stops.", "stops[1]."), kind.to_owned())
    };
    outline.lines().map(split).collect()
}

fn neon() -> String {
    imported(BuiltIn::Neon)
}

/// Table a key is in, and its name.
fn parent<'a>(document: &'a mut DocumentMut, path: &'a str) -> (&'a mut Item, &'a str) {
    let mut item = document.as_item_mut();
    let mut parts = path.split('.').peekable();
    loop {
        let part = parts.next().unwrap();
        if parts.peek().is_none() {
            return (item, part);
        }
        item = match part.strip_suffix("[1]") {
            Some(list) => &mut item[list][0],
            None => &mut item[part],
        };
    }
}

/// File with the value of a key replaced.
fn with(path: &str, value: impl Into<Value>) -> String {
    let mut document: DocumentMut = neon().parse().unwrap();
    let (table, name) = parent(&mut document, path);
    table[name] = Item::Value(value.into());
    document.to_string()
}

fn raw(text: &str) -> Value {
    text.parse().unwrap()
}

fn one(path: &str, kind: ProblemKind) -> Vec<(String, ProblemKind)> {
    vec![(path.to_owned(), kind)]
}

#[test]
fn the_file_the_tests_damage_is_valid() {
    assert_eq!(problems(&neon()), []);
    // Every key of `[colors]`, and every other: none is forgotten below.
    assert!(keys().len() > 100, "{}", keys().len());
}

#[test]
fn each_missing_key_is_reported() {
    for (path, kind) in keys() {
        let mut document: DocumentMut = neon().parse().unwrap();
        let (table, name) = parent(&mut document, &path);
        table.as_table_like_mut().unwrap().remove(name).unwrap();
        let expected = match kind.ends_with("(optional)") {
            true => Vec::new(),
            false => one(&path, ProblemKind::MissingKey),
        };
        assert_eq!(problems(&document.to_string()), expected, "{path}");
    }
}

#[test]
fn each_table_refuses_an_unknown_key() {
    let tables = keys()
        .into_iter()
        .filter(|(_, kind)| kind.contains("table"));
    let tables = tables.map(|(path, kind)| match kind.ends_with("tables") {
        true => format!("{path}[1].other"),
        false => format!("{path}.other"),
    });
    let mut count = 0;
    for path in tables.chain(["other".to_owned()]) {
        let expected = one(&path, ProblemKind::UnknownKey);
        assert_eq!(problems(&with(&path, 1)), expected);
        count += 1;
    }
    assert_eq!(count, 22);
}

#[test]
fn each_key_refuses_another_type() {
    for (path, kind) in keys() {
        let expected = match kind.as_str() {
            kind if kind.contains(" tables") => ValueType::Tables,
            kind if kind.starts_with("table") => ValueType::Table,
            kind if kind.contains("..") => ValueType::Integer,
            _ => ValueType::Text,
        };
        for wrong in ["1.5", "nan", "inf", "true", "1979-05-27", "[1]"] {
            assert_eq!(
                problems(&with(&path, raw(wrong))),
                one(&path, ProblemKind::WrongType { expected }),
                "{path} = {wrong}"
            );
        }
    }
}

#[test]
fn each_color_refuses_a_bad_spelling() {
    let wrong = [
        "",
        "red",
        "#FFF",
        "FFFFFF",
        "#FFFFFFF",
        "#GGGGGG",
        "#FFFFFF80",
        "#+FFFFF",
        "#ÉÉÉ",
        "#FFFFFF 101%",
        "#FFFFFF -1%",
        "#FFFFFF +1%",
        "#FFFFFF 05%",
        "#FFFFFF 50",
        "#FFFFFF 5.5%",
        "#FFFFFF %",
        "#FFFFFF  50%",
        "#FFFFFF50%",
        " #FFFFFF",
        "#FFFFFF ",
        "#FFFFFF 99999999999999999999%",
        "rgb(0, 0, 0)",
        "url(https://exemple.fr)",
    ];
    for (path, kind) in keys() {
        if !kind.contains("color") {
            continue;
        }
        for wrong in wrong {
            assert_eq!(
                problems(&with(&path, wrong)),
                one(&path, ProblemKind::BadColor),
                "{path} = {wrong:?}"
            );
        }
        let translucent = match kind.starts_with("opaque") {
            true => one(&path, ProblemKind::NotOpaque),
            false => Vec::new(),
        };
        assert_eq!(problems(&with(&path, "#abCDef 99%")), translucent, "{path}");
        assert_eq!(problems(&with(&path, "#FFFFFF 100%")), [], "{path}");
    }
}

#[test]
fn each_number_has_its_bounds() {
    let mut count = 0;
    for (path, kind) in keys() {
        let Some((min, max)) = kind.split_once("..") else {
            continue;
        };
        // The format, the lists and the order of the stops have their tests.
        let (Ok(min), Ok(max)) = (min.parse::<i32>(), max.parse::<i32>()) else {
            continue;
        };
        if path == "format" || path.ends_with(".at") {
            continue;
        }
        count += 1;
        let outside = one(&path, ProblemKind::OutOfRange { min, max });
        let (low, high) = (i64::from(min), i64::from(max));
        for inside in [low, high] {
            assert_eq!(problems(&with(&path, inside)), [], "{path} = {inside}");
        }
        for wrong in [low - 1, high + 1, i64::MIN, i64::MAX, 1 << 32] {
            assert_eq!(problems(&with(&path, wrong)), outside, "{path} = {wrong}");
        }
    }
    // Four shadows of three, two patterns, the horizon, seven of a blob.
    assert_eq!(count, 12 + 2 + 1 + 7);
}

#[test]
fn each_choice_is_taken_from_its_list() {
    let mut count = 0;
    for (path, kind) in keys().into_iter().filter(|(_, kind)| kind.contains(" | ")) {
        count += 1;
        let names: Vec<&str> = kind.split(" | ").collect();
        for name in &names {
            assert_eq!(problems(&with(&path, *name)), [], "{path} = {name}");
        }
        for wrong in ["", "Geist", "comic_sans", " none"] {
            let found = problems(&with(&path, wrong));
            let [(key, ProblemKind::UnknownChoice { choices })] = found.as_slice() else {
                panic!("{path} = {wrong}: {found:?}");
            };
            assert_eq!((key, *choices), (&path, names.as_slice()));
        }
    }
    assert_eq!(count, 4);
}

fn stops(places: [i64; 3]) -> Value {
    let stop = |at| format!("{{ color = \"#FFFFFF\", at = {at} }}");
    raw(&format!("[{}]", places.map(stop).join(", ")))
}

#[test]
fn the_stops_of_a_blob_go_from_the_center_to_the_edge() {
    let path = "backdrop.blobs[1].stops";
    for good in [[0, 50, 100], [0, 1, 2], [98, 99, 100]] {
        assert_eq!(problems(&with(path, stops(good))), []);
    }
    for wrong in [[0, 0, 100], [0, 100, 100], [50, 40, 100], [100, 50, 0]] {
        let expected = one(path, ProblemKind::StopsOutOfOrder);
        assert_eq!(problems(&with(path, stops(wrong))), expected, "{wrong:?}");
    }
    let outside = ProblemKind::OutOfRange { min: 0, max: 100 };
    assert_eq!(
        problems(&with(path, stops([-1, 50, 101]))),
        [
            (format!("{path}[1].at"), outside.clone()),
            (format!("{path}[3].at"), outside),
        ]
    );
    let two = raw("[{ color = \"#FFFFFF\", at = 0 }, { color = \"#FFFFFF\", at = 1 }]");
    let count = ProblemKind::WrongCount { min: 3, max: 3 };
    assert_eq!(problems(&with(path, two)), one(path, count));
}

#[test]
fn a_backdrop_has_four_blobs_at_most() {
    let blob = neon()
        .split("[[backdrop.blobs]]")
        .nth(1)
        .unwrap()
        .to_owned();
    let add = |count: usize| neon() + &format!("\n[[backdrop.blobs]]{blob}").repeat(count);
    assert_eq!(problems(&add(3)), []);
    let count = ProblemKind::WrongCount { min: 0, max: 4 };
    assert_eq!(problems(&add(4)), one("backdrop.blobs", count));
    assert_eq!(problems(&with("backdrop.blobs", raw("[]"))), []);
}

#[test]
fn the_format_is_checked() {
    for wrong in [0, -1, i64::MIN] {
        assert_eq!(
            problems(&with("format", wrong)),
            one("format", ProblemKind::OutOfRange { min: 1, max: 1 })
        );
    }
    // A later version: a single line, whatever else is unknown (F500).
    let later = neon().replace("format = 1", "\nformat = 2\nother = 1\ncolors = 3");
    let later = later.replace("\n[colors]", "\n[others]");
    let rejected = Theme::parse(later.as_bytes()).unwrap_err();
    let newer = Problem {
        line: Some(3),
        key: "format".to_owned(),
        kind: ProblemKind::NewerFormat,
    };
    assert_eq!(rejected.problems(), [newer]);
}

/// F499: the name is on one line, visible, and not one of Disvoice's.
#[test]
fn the_name_is_checked() {
    let refused = |name: &str| {
        let found = problems(&with("name", name));
        let [(key, kind)] = found.as_slice() else {
            panic!("{name:?}: {found:?}");
        };
        assert_eq!(key, "name");
        kind.clone()
    };
    assert_eq!(refused(""), ProblemKind::NameLength { max: 64 });
    assert_eq!(
        refused(&"a".repeat(65)),
        ProblemKind::NameLength { max: 64 }
    );
    assert_eq!(refused("a\u{200B}b"), ProblemKind::InvisibleName);
    assert_eq!(
        problems(&with("name", raw("\"a\\nb\""))),
        one("name", ProblemKind::InvisibleName)
    );
    assert_eq!(refused("Noir et Rouge"), ProblemKind::ReservedName);
    assert_eq!(problems(&with("name", "a".repeat(64))), []);
}

/// F499, F502: neither path, nor address, and a veil in any case.
#[test]
fn the_image_is_checked() {
    for wrong in [
        "../fond.png",
        "/etc/passwd",
        "C:\\fond.png",
        "https://a.fr/b.png",
        "NUL",
    ] {
        let path = "backdrop.image.file";
        let expected = one(path, ProblemKind::BadImageName);
        assert_eq!(problems(&with(path, wrong)), expected, "{wrong}");
    }
    let path = "backdrop.image.veil";
    assert_eq!(problems(&with(path, "#000000 30%")), []);
    assert_eq!(
        problems(&with(path, "#000000 29%")),
        one(path, ProblemKind::VeilTooLight { min: 30 })
    );
}
