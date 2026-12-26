//! What the views draw of the playback of a voice channel (F527 to F529),
//! checked on their text (the client has no rendering in tests).

use super::section;

const CALL: &str = include_str!("../call.rs");
const PLAYBACK: &str = include_str!("../playback.rs");
const QUEUE: &str = include_str!("../queue.rs");

/// F528: the banner has its own strip, above what the call view shows: never
/// in the place of a video, nor floating.
#[test]
fn the_banner_never_goes_over_a_video() {
    let render = section(CALL, "fn render(", "\n}");
    let strip = render.find("playback::strip(view, ctx)").expect("strip");
    let body = render.find(".child(body.").expect("body");
    assert!(strip < body);
    for source in [
        include_str!("../mosaic.rs"),
        include_str!("../video_tile.rs"),
    ] {
        assert!(!source.contains("banner"));
    }
    for source in [PLAYBACK, QUEUE] {
        assert!(!source.contains(".absolute()") && !source.contains("deferred"));
    }
}

/// F527: beside the participants wherever they are drawn, without a click.
#[test]
fn what_plays_is_beside_the_participants_and_not_clickable() {
    for (source, drawn) in [
        (CALL, "playback::tile(playing, false, ctx)"),
        (
            include_str!("../webcam.rs"),
            "playback::tile(playing, true, ctx)",
        ),
        (include_str!("../call_row.rs"), "playback::small(one, ctx)"),
        (
            include_str!("../channels.rs"),
            "playback::row(channel, ctx)",
        ),
    ] {
        assert!(source.contains(drawn), "{drawn}");
    }
    for name in ["fn row(", "fn tile(", "fn small("] {
        let drawn = section(PLAYBACK, name, "\n}");
        assert!(
            !drawn.contains("on_click") && !drawn.contains("cursor_pointer"),
            "{name}"
        );
        assert!(drawn.contains("playing.title.clone()"), "{name}");
    }
}

/// F528: every button and every bar that can be moved takes the keyboard.
#[test]
fn the_banner_and_the_queue_are_reached_by_tab() {
    for name in ["fn button(", "fn speed(", "fn queue_button("] {
        assert!(section(PLAYBACK, name, "\n}").contains("by_tab("), "{name}");
    }
    let progress = section(PLAYBACK, "fn progress(", "\n}");
    assert!(progress.contains("if bar.movable") && progress.contains("slider::still("));
    assert!(section(QUEUE, "fn title(", "\n}").contains("by_tab(close, t)"));
    assert!(section(QUEUE, "fn row(", "\n}").contains("by_tab(chip("));
    let by_tab = section(include_str!("../controls.rs"), "fn by_tab(", "\n}");
    assert!(by_tab.contains(".tab_index(0)") && by_tab.contains("keep_focus"));
    let keyboard = include_str!("../../root/keyboard.rs");
    assert!(keyboard.contains("view.reached_by_tab() && !view.covered()"));
}

/// F529: a command is offered with what it does.
#[test]
fn a_command_is_offered_with_its_explanation() {
    let list = section(include_str!("../composer.rs"), "fn suggestions(", "\n}");
    assert!(list.contains("item.help"));
}

/// F518: greyed, the button says why in its tooltip; a click on it, greyed or
/// not, never reaches the card, which would open the warning.
#[test]
fn watch_together_never_opens_the_card() {
    let source = include_str!("../link_preview.rs");
    let button = section(source, "fn watch(", "\n}");
    assert!(button.contains("on_click_here(intent.clone())"));
    let greyed = button.find("Err(why)").expect("greyed");
    let greyed = &button[greyed..];
    assert!(greyed.contains("Tooltip::text(why.clone())"));
    assert!(greyed.contains("cx.stop_propagation()"));
}

/// F539: a note is drawn in the place of the text, its title alone clickable;
/// nothing goes through the formatting.
#[test]
fn a_note_is_drawn_as_it_is() {
    let content = section(include_str!("../message.rs"), "fn content(", "\n}");
    assert!(content.contains("Some(note) => note::render("));
    let note = include_str!("../note.rs");
    assert!(!note.contains("rich_text::"));
    assert_eq!(note.matches(".on_click(ctx").count(), 1);
}
