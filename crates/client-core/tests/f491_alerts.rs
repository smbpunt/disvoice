//! F491: what deletes and what fails have their own colors. The test reads the
//! code of the graphical client, like `f156_style.rs` and for the same reason:
//! the colors of a deletion are read only in the functions listed here, each of
//! which draws an action that deletes or bans, or the "do not disturb" badge.

/// Also holds the rule of `f156_style.rs`.
#[allow(dead_code)]
mod f156;

use std::collections::BTreeSet;
use std::path::Path;

use f156::source;

/// Where the color of a deletion is read, as `file: function`.
const DELETIONS: [&str; 7] = [
    // Buttons of a deletion, solid then small.
    "widgets.rs: button",
    "controls.rs: danger_chip",
    // "Do not disturb".
    "widgets.rs: status_badge",
    // What two presses take away: trash, menu entry, button (F569, F570).
    "widgets/confirm.rs: confirm",
    "widgets/confirm.rs: question",
    // "Delete" of a message, "Remove" a member of a group.
    "message_actions.rs: menu",
    "members.rs: menu",
];

/// What says an error or a failure, with the key it must read.
const FAILURES: [(&str, &str, &str); 13] = [
    ("widgets.rs", "error_text", "alert_text"),
    ("widgets.rs", "icon_button", "alert"),
    ("widgets.rs", "link_colors", "on_alert"),
    ("widgets.rs", "badge_color", "alert"),
    ("notice.rs", "look", "alert"),
    ("admin_storage.rs", "alert_banner", "alert"),
    ("composer.rs", "footer", "alert_text"),
    ("controls.rs", "unheard_text", "alert_text"),
    ("call_bar.rs", "link", "alert_text"),
    ("logs.rs", "color", "alert_text"),
    ("search_results.rs", "failed", "alert_text"),
    ("webcam.rs", "problem_text", "alert_text"),
    ("webcam.rs", "small_note", "alert_text"),
];

fn views() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/src/views")
}

/// Rust files under `dir`, tests aside, with their path from `views/`.
fn files(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_stem().is_some_and(|name| name == "tests") {
            continue;
        }
        if path.is_dir() {
            files(&path, out);
        } else {
            let name = path.strip_prefix(views()).unwrap().to_owned();
            let code = source::code(&std::fs::read_to_string(&path).unwrap());
            let name = name.to_string_lossy().replace('\\', "/");
            out.push((name, code));
        }
    }
}

/// Words of `code`, each with the function it is in.
fn words(code: &str) -> Vec<(&str, &str)> {
    let mut within = "";
    let mut before = "";
    let mut words = Vec::new();
    for word in code.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if word.is_empty() {
            continue;
        }
        if before == "fn" {
            within = word;
        }
        words.push((within, word));
        before = word;
    }
    words
}

#[test]
fn no_view_draws_an_error_with_the_color_of_a_deletion() {
    let mut read = Vec::new();
    files(&views(), &mut read);
    assert!(read.len() > 35, "{} files read only", read.len());
    let found: BTreeSet<String> = read
        .iter()
        .flat_map(|(file, code)| {
            let words = words(code).into_iter();
            let danger = words.filter(|(_, word)| is_deletion(word));
            danger.map(move |(within, _)| format!("{file}: {within}"))
        })
        .collect();
    let expected = DELETIONS.map(str::to_owned).into_iter().collect();
    assert_eq!(found, expected);
}

/// The keys of the theme for a deletion.
fn is_deletion(word: &str) -> bool {
    matches!(word, "danger" | "on_danger" | "danger_text")
}

#[test]
fn what_fails_reads_the_color_of_the_alerts() {
    let mut read = Vec::new();
    files(&views(), &mut read);
    for (file, function, key) in FAILURES {
        let (_, code) = read.iter().find(|(name, _)| name == file).unwrap();
        let reads = words(code)
            .into_iter()
            .any(|(within, word)| within == function && word == key);
        assert!(reads, "{file}: {function} does not read {key}");
    }
}

/// F490: no view asks which theme applies, nor whether it is dark: it draws
/// its values. The tab where one is chosen names them, and the title bar of
/// the system is asked to be dark.
#[test]
fn no_view_asks_which_theme_applies() {
    let mut read = Vec::new();
    files(&views(), &mut read);
    for (file, code) in &read {
        if matches!(file.as_str(), "appearance.rs" | "system_bar.rs") {
            continue;
        }
        let words = words(code).into_iter();
        let asked: Vec<_> = words
            .filter(|(_, word)| matches!(*word, "BuiltIn" | "ThemeChoice" | "ThemeName" | "dark"))
            .collect();
        assert_eq!(asked, [], "{file}");
    }
}

#[test]
fn a_word_is_found_in_its_function() {
    let code = source::code("fn a() { danger }\nfn b() { \"danger\" } // danger");
    let found: Vec<_> = words(&code)
        .into_iter()
        .filter(|(_, word)| is_deletion(word))
        .collect();
    assert_eq!(found, [("a", "danger")]);
}
