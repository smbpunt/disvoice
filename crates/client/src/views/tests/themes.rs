//! Where the views read the colors V1.13 set apart, checked on their text
//! (the client has no rendering in tests).

use super::section;

/// F490, F491: the halo and the ring of who speaks around the large pictures
/// only, photo or webcam; the small ones keep their ring alone.
#[test]
fn the_halo_is_around_the_large_pictures_of_the_call() {
    let call = include_str!("../call.rs");
    for large in ["fn ringed(", "fn filmed("] {
        assert!(section(call, large, "\n}").contains(".shadow(speaking_halo("));
    }
    for small in [
        include_str!("../call_row.rs"),
        include_str!("../participants.rs"),
        include_str!("../home_calm.rs"),
    ] {
        assert!(!small.contains("speaking_halo"));
    }
}

/// F491: "Leave" has its own colors, in the call bar only.
#[test]
fn leave_has_its_own_button() {
    let bar = include_str!("../call_bar.rs");
    let leave = section(bar, "\"call-leave\"", "Intent::LeaveVoice");
    assert!(leave.contains("ButtonKind::Leave"));
    let button = section(include_str!("../widgets.rs"), "fn button(", "\n}");
    assert!(button.contains("(c.leave, c.on_leave, c.leave_border)"));
}

/// F176, F491: a folder never takes the tint of the initials.
#[test]
fn folders_have_their_own_colors() {
    let folder = include_str!("../servers/folder.rs");
    assert!(folder.contains("t.color.folder(folder.color)"));
    assert!(folder.contains("t.color.folder(tint)"));
    assert!(!folder.contains("color.tint("));
}

/// F491: the knob of a switch reads on its track, on as off.
#[test]
fn the_knob_of_a_switch_changes_with_it() {
    let switch = section(include_str!("../controls.rs"), "fn switch(", "\n}");
    assert!(switch.contains("t.color.on_accent") && switch.contains("t.color.knob_off"));
}

/// The bar of the voice channel one is in takes no room: "Light" and "Dark",
/// where it is not seen, keep their rows as they were.
#[test]
fn the_bar_of_the_current_channel_moves_nothing() {
    let edge = section(include_str!("../channels.rs"), "fn edge(", "\n}");
    assert!(edge.contains(".absolute()") && edge.contains("t.color.accent_edge"));
}

/// F495: titles and section titles in the fonts of the theme; a section title
/// too long is cut by an ellipsis on its one line.
#[test]
fn titles_take_the_fonts_of_the_theme() {
    let widgets = include_str!("../widgets.rs");
    let title = section(widgets, "fn title_text(", "\n}");
    assert!(title.contains("t.font.title.family") && title.contains("t.font.title.weight"));
    for user in ["fn heading(", "fn two_tone("] {
        assert!(section(widgets, user, "\n}").contains("title_text("));
    }
    let capitals = section(widgets, "fn capitals(", "\n}");
    assert!(capitals.contains("t.font.section.family"));
    assert!(capitals.contains("t.font.section.weight"));
    let label = section(widgets, "fn section_label(", "\n}");
    assert!(label.contains("one_line(capitals(text, t))"));
    let line = section(widgets, "fn one_line(", "\n}");
    assert!(line.contains("line_clamp(1)") && line.contains("text_ellipsis()"));
}
