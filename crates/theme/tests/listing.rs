//! F500: every problem of a file is listed, each with its line.

mod common;

use common::imported;
use disvoice_theme::{BuiltIn, ImageProblem, ProblemKind, Reading, Theme};
use toml_edit::{DocumentMut, Item};

fn neon() -> String {
    imported(BuiltIn::Neon)
}

/// F500: the problem of the image joins those of the file.
#[test]
fn the_problem_of_the_image_joins_the_others() {
    let line_of = |file: &str, text: &str| {
        let line = file.lines().position(|line| line.starts_with(text));
        Some(line.unwrap() as u32 + 1)
    };
    let mut file = neon();
    for wrong in [false, true] {
        if wrong {
            file = file.replace("name = \"Test\"", "name = \"\"");
        }
        let mut reading = Reading::new(file.as_bytes());
        assert_eq!(reading.image().unwrap().as_str(), "fond.png");
        reading.refuse_image(ImageProblem::TooHeavy);
        let rejected = reading.finish().unwrap_err();
        let image = rejected.problems().last().unwrap();
        assert_eq!(image.line, line_of(&file, "file ="));
        assert_eq!(image.kind, ProblemKind::Image(ImageProblem::TooHeavy));
        assert_eq!(rejected.problems().len(), 1 + usize::from(wrong));
    }
}

#[test]
fn a_malformed_file_gives_a_single_line() {
    let line = |file: &[u8]| {
        let rejected = Theme::parse(file).unwrap_err();
        let [problem] = rejected.problems() else {
            panic!("{rejected:?}");
        };
        assert_eq!(problem.kind, ProblemKind::Malformed);
        problem.line
    };
    assert_eq!(line(b"format = 1\nname = \n"), Some(2));
    assert_eq!(line(b"format = 1\nname = \"a\"\nname = \"b\"\n"), Some(3));
    assert_eq!(line(b"format = 1\nname = \"\"\"\na\"\"\"\n"), Some(2));
    assert_eq!(line(b"format = 1\n\n# \xFF\n"), Some(3));
    assert_eq!(line(b"format = 1\nname = \"a\0\"\n"), Some(2));
}

/// F500: all the problems at once, in the order of the lines, each with its
/// own.
#[test]
fn every_problem_is_listed_with_its_line() {
    let file = "\u{FEFF}format = 1\r\nname = \"Test\"\r\nspeed = 3\r\n\r\n[fonts]\r\n\
                title = \"arial\"\r\n\r\n[shadows]\r\n\
                panel = { color = \"#000000\", y = 41, blur = 0, spread = nan }\r\n\
                card = 3\r\n\r\n[shadows.floating]\r\ny = 1\r\nblur = 1\r\nspread = 1\r\n\r\n\
                [backdrop]\r\ngrain = \"none\"\r\nvignette = \"black\"\r\nblobs = [\r\n  \
                { anchor = \"top\" },\r\n]\r\n";
    let rejected = Theme::parse(file.as_bytes()).unwrap_err();
    let found: Vec<(Option<u32>, &str)> = rejected
        .problems()
        .iter()
        .map(|problem| (problem.line, problem.key.as_str()))
        .collect();
    let blob = [
        "x", "y", "width", "height", "opacity", "blur", "drift", "stops",
    ]
    .map(|key| format!("backdrop.blobs[1].{key}"));
    let mut expected = vec![
        (None, "colors"),
        (None, "avatars"),
        (None, "folders"),
        (Some(3), "speed"),
        (Some(5), "fonts.section"),
        (Some(6), "fonts.title"),
        (Some(8), "shadows.speaking"),
        (Some(9), "shadows.panel.y"),
        (Some(9), "shadows.panel.spread"),
        (Some(10), "shadows.card"),
        (Some(12), "shadows.floating.color"),
        (Some(17), "backdrop.grid"),
        (Some(17), "backdrop.lines"),
        (Some(17), "backdrop.horizon"),
        (Some(19), "backdrop.vignette"),
        (Some(21), "backdrop.blobs[1].anchor"),
    ];
    expected.extend(blob.iter().map(|key| (Some(21), key.as_str())));
    assert_eq!(found, expected);
}

/// The same values written another way are the same theme.
#[test]
fn tables_can_be_written_in_line_or_not() {
    let theme = |file: &str| Theme::parse(file.as_bytes()).unwrap();
    let mut document: DocumentMut = neon().parse().unwrap();
    for name in ["colors", "avatars", "shadows", "backdrop"] {
        let table = document[name].clone().into_table().unwrap();
        document[name] = Item::Value(table.into_inline_table().into());
    }
    let in_line = document.to_string();
    assert!(!in_line.contains("[[backdrop.blobs]]"));
    assert_eq!(theme(&in_line), theme(&neon()));
}
