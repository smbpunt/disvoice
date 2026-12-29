//! What the views do with the title bar (F228, F556), checked on their text (the
//! client has no rendering in tests).

use super::outbound::sources;
use super::section;

const CONTROLS: &str = include_str!("../window_controls.rs");
const TOP_BAR: &str = include_str!("../top_bar.rs");
const SHELL: &str = include_str!("../../shell.rs");
const ROOT: &str = include_str!("../../root.rs");

/// The code of the client, without these tests.
fn views() -> impl Iterator<Item = (String, String)> {
    let files = sources().into_iter();
    files.filter(|(name, _)| !name.starts_with("views/tests/"))
}

/// F556: the zones are written in each frame by the shell, after the root that
/// records them, and never by the root itself: GPUI loses those of a cached
/// drawing.
#[test]
fn the_zones_are_written_in_each_frame() {
    let render = section(SHELL, "impl Render for Shell", "\n}");
    let app = render.find(".child(app)").expect("root");
    let zones = render.find(".child(self.title_zones.renew())");
    assert!(app < zones.expect("zones"));
    let render = section(ROOT, "impl Render for Root", "\n}");
    let clear = render.find("self.places.clear()").expect("clear");
    assert!(clear < render.find("screen(&view, &ctx").expect("drawn"));
    let forgotten = section(include_str!("../mod.rs"), "impl Places", "\n}");
    assert!(forgotten.contains("self.title.clear()"));
    for (name, code) in views() {
        assert!(!code.contains(".window_control_area("), "{name}");
    }
}

/// F228, F556: the row that moves the window is recorded before anything is put
/// in it, so that what is clickable there is not in the zone; each button is
/// one too.
#[test]
fn the_row_and_the_buttons_are_zones() {
    let row = ".child(zones.marker(WindowControlArea::Drag))";
    assert_eq!(CONTROLS.matches(row).count(), 2, "macOS and Windows");
    assert!(CONTROLS.contains(".child(ctx.title_zones.marker(area))"));
    for drawn in ["fn render(", "fn frame("] {
        let drawn = section(TOP_BAR, drawn, "\n}");
        let marked = drawn
            .find("window_controls::window_gestures(")
            .expect("row");
        assert!(marked < drawn.find(".child").expect("children"));
    }
}

/// F306, F556: whatever menu stops the press made outside it goes by the same
/// rule, which lets it reach the title bar.
#[test]
fn every_menu_lets_the_title_bar_be_pressed() {
    let mut menus = Vec::new();
    for (name, code) in views() {
        for outside in code.split(".on_mouse_down_out(").skip(1) {
            let body = outside.split("\n        })").next().expect("body");
            assert!(!body.contains("stop_propagation"), "{name}");
            if body.contains("zones.press_outside(event, window, cx)") {
                menus.push(name.clone());
            }
        }
    }
    menus.sort();
    let known = [
        "call_bar",
        "member_card",
        "members",
        "message_actions",
        "select",
    ];
    assert_eq!(menus, known.map(|name| format!("views/{name}.rs")));
}
