//! The file provided with the server (F632): it has every option that the
//! server reads, explained as in a file that the server writes.

use std::ops::Range;

use toml_edit::{DocumentMut, Item};

use super::super::complete::absent_options;
use super::super::render::render;
use super::super::{DEFAULT_CONFIG, vocabulary as word};
use super::complete::{ANNOTATED, all_options, place};
use super::doc;

/// Lines of a section of a file, or those before the first one.
fn lines_of(text: &str, section: Option<&str>) -> Range<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let start = section.map_or(0, |section| {
        let header = format!("[{section}]");
        let found = lines.iter().position(|line| *line == header);
        found.unwrap_or_else(|| panic!("{header} is missing")) + 1
    });
    let next = lines[start..].iter().position(|line| line.starts_with('['));
    start..next.map_or(lines.len(), |next| start + next)
}

/// Comment that ends just above a line, without its frame.
fn comment_above(text: &str, line: usize) -> String {
    let lines: Vec<&str> = text.lines().take(line).collect();
    let start = lines.iter().rposition(|line| !line.starts_with('#'));
    let comment = lines[start.map_or(0, |line| line + 1)..].iter();
    let framed = comment.filter(|line| !line.starts_with("# ---"));
    framed.map(|line| format!("{line}\n")).collect()
}

/// Line that writes an option, or that shows how to.
fn line_of(text: &str, section: Option<&str>, key: &str) -> usize {
    let start = format!("{key} = ");
    let mut lines = text.lines().enumerate();
    let range = lines_of(text, section);
    let found = lines.find(|(number, line)| {
        range.contains(number) && line.strip_prefix("# ").unwrap_or(line).starts_with(&start)
    });
    let (number, _) = found.unwrap_or_else(|| panic!("{section:?} {key} is missing"));
    number
}

/// F632: every option that the server reads is in the provided file, as a line
/// or, without a starting value, as an example; with the comment that the server
/// writes.
#[test]
fn every_option_read_is_in_the_provided_file_with_the_same_comment() {
    let rendered: DocumentMut = render(&doc(ANNOTATED)).parse().unwrap();
    let absent = absent_options(DEFAULT_CONFIG).unwrap();
    for option in all_options() {
        let (section, key) = place(option);
        let line = line_of(DEFAULT_CONFIG, section.as_deref(), &key);
        let written = DEFAULT_CONFIG.lines().nth(line).unwrap();
        assert_eq!(
            written.starts_with("# "),
            absent.contains(&option),
            "{option}"
        );
        let table = match &section {
            Some(section) => rendered[section.as_str()].as_table().unwrap(),
            None => rendered.as_table(),
        };
        let (found, value) = table.get_key_value(&key).expect("option never written");
        assert!(
            value.is_value(),
            "{option} is a section without its options"
        );
        let comment = found
            .leaf_decor()
            .prefix()
            .and_then(|prefix| prefix.as_str());
        let comment = comment.unwrap_or_default();
        // The first one comes after the header of the file.
        assert_eq!(comment_above(DEFAULT_CONFIG, line), comment, "{option}");
    }
}

/// The comment of each section is the same too, and names the options that
/// have no starting value, which a new section does not write.
#[test]
fn every_section_has_the_same_comment_in_the_provided_file() {
    let rendered: DocumentMut = render(&doc(ANNOTATED)).parse().unwrap();
    for (section, _) in word::SECTIONS {
        let table = rendered.get(section).and_then(Item::as_table).unwrap();
        let comment = table.decor().prefix().and_then(|prefix| prefix.as_str());
        let comment = comment.unwrap().trim_start();
        let header = lines_of(DEFAULT_CONFIG, Some(section)).start - 1;
        assert_eq!(comment_above(DEFAULT_CONFIG, header), comment, "{section}");
        for option in absent_options(DEFAULT_CONFIG).unwrap() {
            let (of, key) = place(option);
            let named = comment.contains(&format!("{key} = …"))
                || comment.contains(&format!("{key} = \"…\""));
            assert!(of.as_deref() != Some(section) || named, "{option}");
        }
    }
}

/// F627: the header, written in two places, tells in both that the server adds
/// its new options by itself.
#[test]
fn both_headers_say_that_new_options_are_added() {
    let rendered = render(&doc(ANNOTATED));
    let rule = |text: &str| {
        let start = text.find("# - une nouvelle version du serveur ajoute ici");
        let rest = &text[start.expect("rule missing")..];
        rest[..rest.find("#\n").unwrap()].to_owned()
    };
    assert_eq!(rule(DEFAULT_CONFIG), rule(&rendered));
}

/// F632: the fields of the blocks are all explained, and every root field is an
/// option, a section or a list of blocks.
#[test]
fn every_field_of_a_block_is_explained_in_the_provided_file() {
    let explained = |key: &str| {
        DEFAULT_CONFIG.lines().any(|line| {
            let line = line.trim_start_matches(['#', ' ']);
            let rest = line.strip_prefix(key);
            rest.is_some_and(|rest| rest.starts_with("  ") || rest.starts_with(" = "))
        })
    };
    let blocks = [word::ROLE_KEYS, word::BAN_KEYS, word::CHANNEL_KEYS].concat();
    let missing: Vec<&str> = blocks.into_iter().filter(|key| !explained(key)).collect();
    assert!(missing.is_empty(), "{missing:?}");
    for block in word::BLOCKS {
        assert!(DEFAULT_CONFIG.contains(&format!("[[{block}]]")), "{block}");
    }
    assert!(line_of(DEFAULT_CONFIG, None, word::CONFIG_VERSION) > 0);
}
