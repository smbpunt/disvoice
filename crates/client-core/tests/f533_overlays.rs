//! F533: the web component of the video player goes in front of everything
//! the client draws, so the rule of what plays has to know all that opens
//! over a page. The test reads the graphical client and counts, file by
//! file, what floats, what leaves the flow of the page and what takes the
//! mouse from what is under it; one more, or one in a new file, fails until
//! it is answered for: in `Overlay` (`client-core/src/app/overlay.rs`) if it
//! can reach the call view, then here.

use std::collections::BTreeMap;
use std::path::Path;

/// What a menu, a card, a panel or a window is drawn with. An element out of
/// the flow (`.absolute()`) can go over its neighbours without taking the
/// mouse, and what is dragged follows the pointer anywhere.
const FLOATS: [&str; 8] = [
    "floating_menu(",
    "menu_at(",
    "deferred(",
    "anchored(",
    ".occlude()",
    ".absolute()",
    ".on_drag(",
    "hoverable_tooltip(",
];

/// Within its own avatar, picture, field or slider, whose size it has.
const INSIDE: &str = "within its own element, never over a neighbour";

/// In the chat, which takes the place of the call view.
const CHAT: &str = "in the chat, never with the call view";

/// Drawn on a video, whose place is never that of the player.
const VIDEO: &str = "over a shared video or a webcam, never the player";

/// Files that draw some, how many, and the answer of the rule.
const KNOWN: &[(&str, usize, &str)] = &[
    ("measure.rs", 1, "nothing is drawn: a probe of the measures"),
    (
        "shell.rs",
        2,
        "the backdrop and the page itself, all under the player",
    ),
    (
        "tooltip.rs",
        1,
        "a tooltip that opens over the pointer, away from the player, and under it",
    ),
    (
        "views/admin.rs",
        2,
        "Overlay::Window: a page of its own, nothing of the call is drawn under it",
    ),
    (
        "views/admin_moves.rs",
        4,
        "in the administration page, which hides the call: the name of a dragged row, its zones",
    ),
    (
        "views/admin_settings.rs",
        2,
        "within that same page, over its list",
    ),
    ("views/attachments.rs", 1, CHAT),
    ("views/bubble.rs", 6, VIDEO),
    ("views/call.rs", 1, INSIDE),
    ("views/call_bar.rs", 2, "Overlay::ShareMenu"),
    (
        "views/channels.rs",
        4,
        "Overlay::ServerMenu, Overlay::LevelMenu; a bar inside a channel",
    ),
    ("views/chat.rs", 2, CHAT),
    (
        "views/controls.rs",
        1,
        "nobody hears me: the call view keeps its room above the call bar",
    ),
    ("views/direct.rs", 2, INSIDE),
    ("views/emoji_picker.rs", 2, "Overlay::Pickers"),
    ("views/gif_picker.rs", 1, "Overlay::Pickers"),
    (
        "views/home_button.rs",
        3,
        "the title bar, never over a page",
    ),
    ("views/image_viewer.rs", 5, "Overlay::ImageViewer"),
    ("views/launcher.rs", 2, "Overlay::Launcher"),
    ("views/member_card.rs", 2, "Overlay::Window"),
    ("views/members.rs", 1, "Overlay::ParticipantMenu"),
    ("views/message_actions.rs", 2, "Overlay::MessageMenu"),
    ("views/modals.rs", 2, "Overlay::Window"),
    ("views/notifications.rs", 1, "Overlay::LevelMenu"),
    ("views/player_layer.rs", 1, "nothing is drawn: a marker"),
    (
        "views/queue/drag.rs",
        1,
        "the title of a dragged row: over the player it goes under it",
    ),
    ("views/reactions.rs", 3, "Overlay::ReactionTip"),
    ("views/select.rs", 4, "Overlay::Dropdown"),
    (
        "views/servers/card.rs",
        1,
        "dragged on \"Your servers\", a page of its own: MainView::Elsewhere",
    ),
    ("views/servers/folder.rs", 2, "Overlay::FolderMenu"),
    (
        "views/settings.rs",
        2,
        "a page of its own: MainView::Elsewhere",
    ),
    (
        "views/slider.rs",
        6,
        "within the slider; nothing is drawn under the pointer of a drag",
    ),
    ("views/status_menu.rs", 2, "Overlay::StatusMenu"),
    ("views/theme_preview.rs", 1, "in the settings page"),
    (
        "views/thread_text/gestures.rs",
        1,
        "nothing is drawn: what listens to the mouse, the size of the thread",
    ),
    ("views/title_zones.rs", 2, "nothing is drawn: markers"),
    ("views/top_bar.rs", 6, "the title bar, never over a page"),
    ("views/video.rs", 2, VIDEO),
    ("views/video_places.rs", 1, "nothing is drawn: a marker"),
    ("views/video_tile.rs", 3, VIDEO),
    (
        "views/viewer.rs",
        1,
        "the layer of the videos, drawn at their places only",
    ),
    ("views/viewer_window.rs", 1, "in a window of its own"),
    ("views/webcam.rs", 1, VIDEO),
    ("views/widgets.rs", 4, "the two helpers themselves"),
    ("views/widgets/avatar.rs", 2, INSIDE),
    (
        "views/widgets/inline_name.rs",
        3,
        "a field over its name and a line under it, in the chat or \"Your servers\"",
    ),
    ("views/widgets/ring.rs", 2, INSIDE),
    ("views/widgets/tile.rs", 1, INSIDE),
    (
        "views/window_controls.rs",
        3,
        "the title bar, never over a page",
    ),
];

/// Tooltips given otherwise than by `Tooltip::text` on the same line, and how
/// many: they still are that one. `Tooltip::on` is that one too, on the side of
/// the pointer where the player is not.
const OTHER_TOOLTIPS: [(&str, usize); 4] = [
    ("views/controls.rs", 1),
    ("views/notice.rs", 1),
    ("views/playback.rs", 2),
    ("views/queue/row.rs", 1),
];

/// Lines of code of `source` that hold one of `patterns`.
fn lines<'a>(source: &'a str, patterns: &'a [&str]) -> impl Iterator<Item = &'a str> {
    let code = source.lines().map(str::trim_start);
    code.filter(|line| !line.starts_with("//"))
        .filter(|line| patterns.iter().any(|pattern| line.contains(pattern)))
}

/// How many draw something that floats.
fn floating(source: &str) -> usize {
    lines(source, &FLOATS).count()
}

/// How many give a tooltip that is not plain text.
fn odd_tooltips(source: &str) -> usize {
    lines(source, &[".tooltip("])
        .filter(|line| !line.contains(".tooltip(Tooltip::text("))
        .count()
}

/// Adds the files under `dir` where `count` finds some, by their path from
/// `root`; answers how many files were read.
fn read(
    root: &Path,
    dir: &Path,
    count: fn(&str) -> usize,
    found: &mut BTreeMap<String, usize>,
) -> usize {
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" {
                files += read(root, &path, count, found);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files += 1;
            let count = count(&std::fs::read_to_string(&path).unwrap());
            let shown = path.strip_prefix(root).unwrap().to_string_lossy();
            if count > 0 {
                found.insert(shown.replace('\\', "/"), count);
            }
        }
    }
    files
}

/// What `count` finds in the graphical client.
fn in_the_client(count: fn(&str) -> usize) -> BTreeMap<String, usize> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/src");
    let mut found = BTreeMap::new();
    let files = read(&root, &root, count, &mut found);
    assert!(files > 35, "{files} files read only");
    found
}

#[test]
fn all_that_opens_over_a_page_is_known_to_the_rule() {
    let known: BTreeMap<_, _> = KNOWN
        .iter()
        .map(|(file, count, _)| ((*file).to_owned(), *count))
        .collect();
    let found = in_the_client(floating);
    assert_eq!(found, known, "answer for it in `Overlay`, then here (F533)");
}

/// F533: a tooltip is a line of text, drawn under the player and never over
/// it; one that holds more would be a card the rule does not know.
#[test]
fn a_tooltip_is_only_text() {
    let known: BTreeMap<_, _> = OTHER_TOOLTIPS
        .iter()
        .map(|(file, count)| ((*file).to_owned(), *count))
        .collect();
    assert_eq!(in_the_client(odd_tooltips), known);
}

#[test]
fn a_menu_is_found_and_a_comment_is_not() {
    assert_eq!(floating("    floating_menu(body)\n    div().occlude()"), 2);
    // Neither takes the mouse, both could go over the player.
    assert_eq!(floating("    raised(t)\n        .absolute()"), 1);
    assert_eq!(floating("    tile.on_drag(drag, |_, _, _, cx| {"), 1);
    assert_eq!(floating("    // see floating_menu(\n    div()"), 0);
    assert_eq!(odd_tooltips(".tooltip(Tooltip::text(title))"), 0);
    assert_eq!(odd_tooltips(".tooltip(|_, cx| card(cx))"), 1);
}
