//! F505: `docs/THEMES.md` says what the code reads.
//!
//! Each table of keys of the file starts with the column `Clé` and follows a
//! comment naming the tables of a theme it describes:
//! `<!-- keys: backdrop.grid backdrop.lines -->`, `.` for the root.

use std::collections::BTreeSet;

use disvoice_theme::{ImageTones, Rgb, Theme, format_outline};

const DOCUMENT: &str = include_str!("../../../docs/THEMES.md");

/// The keys the tables of the document describe, as `format_outline` names
/// them.
fn documented_keys() -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut tables: Option<Vec<&str>> = None;
    let mut in_keys = false;
    for line in DOCUMENT.lines() {
        if let Some(marker) = line.strip_prefix("<!-- keys:") {
            let names = marker.strip_suffix("-->").expect("unclosed marker");
            tables = Some(names.split_whitespace().collect());
        } else if line.starts_with("| Clé |") {
            assert!(tables.is_some(), "a table of keys without its marker");
            in_keys = true;
        } else if !line.starts_with('|') {
            assert!(
                in_keys || tables.is_none() || line.is_empty(),
                "a marker without its table: {line}"
            );
            if in_keys {
                (in_keys, tables) = (false, None);
            }
        } else if in_keys && !line.starts_with("| ---") {
            let key = key_of(line);
            for table in tables.iter().flatten() {
                let path = match *table {
                    "." => key.to_owned(),
                    table => format!("{table}.{key}"),
                };
                assert!(keys.insert(path), "documented twice: {line}");
            }
        }
    }
    keys
}

/// The key of a row, alone between backquotes in its first cell.
fn key_of(row: &str) -> &str {
    let cell = row.split('|').nth(1).unwrap_or_default().trim();
    let key = cell
        .strip_prefix('`')
        .and_then(|cell| cell.strip_suffix('`'));
    key.unwrap_or_else(|| panic!("no key in this row: {row}"))
}

/// The `toml` blocks of the document.
fn examples() -> Vec<String> {
    let mut blocks = Vec::new();
    let mut block: Option<String> = None;
    for line in DOCUMENT.lines() {
        match &mut block {
            None if line == "```toml" => block = Some(String::new()),
            None => {}
            Some(_) if line == "```" => blocks.extend(block.take()),
            Some(text) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    blocks
}

/// The example to copy: the only block that is a whole file.
fn whole_example() -> String {
    let mut whole = examples();
    whole.retain(|block| block.lines().any(|line| line.starts_with("format = ")));
    assert_eq!(whole.len(), 1, "one whole example is expected");
    whole.remove(0)
}

fn assert_imports_cleanly(file: &str, image: Option<ImageTones>) {
    let theme = Theme::parse(file.as_bytes()).unwrap_or_else(|rejected| {
        panic!("{:?}", rejected.problems());
    });
    assert_eq!(theme.contrast_warnings(image), []);
}

#[test]
fn the_documented_keys_are_those_of_the_code() {
    let outline = format_outline();
    let code: BTreeSet<String> = outline
        .lines()
        .map(|line| line.split_once(':').expect("path: value").0.to_owned())
        .collect();
    let documented = documented_keys();
    let missing: Vec<_> = code.difference(&documented).collect();
    let unknown: Vec<_> = documented.difference(&code).collect();
    assert!(
        missing.is_empty() && unknown.is_empty(),
        "not documented: {missing:?}; not in the code: {unknown:?}"
    );
}

#[test]
fn the_example_imports_without_problem_or_warning() {
    assert_imports_cleanly(&whole_example(), None);
}

/// The image is shown apart: put where the document says, in place of the
/// blob, it gives no warning whatever the picture, as it promises.
#[test]
fn the_example_of_an_image_replaces_the_blob_without_warning() {
    let image = examples()
        .into_iter()
        .find(|block| block.contains("[backdrop.image]"))
        .expect("an example of an image");
    let whole = whole_example();
    let (before, _) = whole
        .split_once("[[backdrop.blobs]]")
        .expect("a blob at the end of the example");
    let any_picture = ImageTones {
        lightest: Rgb::new(255, 255, 255),
        darkest: Rgb::new(0, 0, 0),
    };
    assert_imports_cleanly(&format!("{before}{image}"), Some(any_picture));
}
