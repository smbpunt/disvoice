//! F533: the web component of the video player goes in front of everything
//! the client draws, so the rule of what plays has to know all that opens
//! over a page. The test reads the graphical client and counts, file by
//! file, what floats or takes the mouse from what is under it; one more, or
//! one in a new file, fails until it is answered for: in `Overlay`
//! (`client-core/src/app/overlay.rs`) if it can reach the call view, then
//! here.

use std::collections::BTreeMap;
use std::path::Path;

/// What a menu, a card, a panel or a window is drawn with.
const FLOATS: [&str; 4] = ["floating_menu(", "menu_at(", "deferred(", ".occlude()"];

/// Views that draw some, how many, and the answer of the rule.
const KNOWN: [(&str, usize, &str); 18] = [
    (
        "bubble.rs",
        1,
        "webcam over a shared video, never the player",
    ),
    ("call_bar.rs", 1, "Overlay::ShareMenu"),
    ("channels.rs", 2, "Overlay::ServerMenu, Overlay::LevelMenu"),
    ("emoji_picker.rs", 1, "Overlay::Pickers"),
    ("image_viewer.rs", 1, "Overlay::ImageViewer"),
    ("launcher.rs", 1, "Overlay::Launcher"),
    ("member_card.rs", 2, "Overlay::Window"),
    ("members.rs", 1, "Overlay::ParticipantMenu"),
    ("message_actions.rs", 1, "Overlay::MessageMenu"),
    ("modals.rs", 1, "Overlay::Window"),
    ("reactions.rs", 2, "Overlay::ReactionTip"),
    ("select.rs", 2, "Overlay::Dropdown"),
    ("servers/folder.rs", 1, "Overlay::FolderMenu"),
    ("settings.rs", 1, "a page of its own: MainView::Elsewhere"),
    ("status_menu.rs", 1, "Overlay::StatusMenu"),
    ("top_bar.rs", 3, "the title bar, never over a page"),
    ("widgets.rs", 4, "the two helpers themselves"),
    ("window_controls.rs", 3, "the title bar, never over a page"),
];

/// Lines of code of `source` that draw something of the kind.
fn floating(source: &str) -> usize {
    let code = source.lines().map(str::trim_start);
    code.filter(|line| !line.starts_with("//"))
        .filter(|line| FLOATS.iter().any(|float| line.contains(float)))
        .count()
}

/// Adds the files under `dir` that draw some, by their path from `root`;
/// answers how many files were read.
fn read(root: &Path, dir: &Path, found: &mut BTreeMap<String, usize>) -> usize {
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" {
                files += read(root, &path, found);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files += 1;
            let count = floating(&std::fs::read_to_string(&path).unwrap());
            let shown = path.strip_prefix(root).unwrap().to_string_lossy();
            if count > 0 {
                found.insert(shown.replace('\\', "/"), count);
            }
        }
    }
    files
}

#[test]
fn all_that_opens_over_a_page_is_known_to_the_rule() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/src");
    let mut found = BTreeMap::new();
    let files = read(&root, &root, &mut found);
    assert!(files > 35, "{files} files read only");
    let known: BTreeMap<_, _> = KNOWN
        .iter()
        .map(|(file, count, _)| (format!("views/{file}"), *count))
        .collect();
    assert_eq!(found, known, "answer for it in `Overlay`, then here (F533)");
}

#[test]
fn a_menu_is_found_and_a_comment_is_not() {
    assert_eq!(floating("    floating_menu(body)\n    div().occlude()"), 2);
    assert_eq!(floating("    // see floating_menu(\n    div()"), 0);
}
