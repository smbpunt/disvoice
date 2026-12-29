//! What the views draw of the playback of a voice channel (F517, F527 to
//! F529, F546, F549), checked on their text (the client has no rendering in tests).

use super::section;

const CALL: &str = include_str!("../call.rs");
const PLAYBACK: &str = include_str!("../playback.rs");
const PLAYING: &str = include_str!("../playing.rs");
const QUEUE: &str = include_str!("../queue.rs");
const LOOKUP: &str = include_str!("../lookup.rs");
const COMPOSER: &str = include_str!("../composer.rs");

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
    for source in [PLAYBACK, PLAYING, QUEUE] {
        assert!(!source.contains(".absolute()") && !source.contains("deferred"));
    }
}

/// F527: beside the participants wherever they are drawn, without a click.
#[test]
fn what_plays_is_beside_the_participants_and_not_clickable() {
    for (source, drawn) in [
        (CALL, "playing::tile(playing, false, ctx)"),
        (
            include_str!("../webcam.rs"),
            "playing::tile(playing, true, ctx)",
        ),
        (include_str!("../call_row.rs"), "playing::small(one, ctx)"),
        (
            include_str!("../channels.rs"),
            "playing::rows(channel, ctx)",
        ),
    ] {
        assert!(source.contains(drawn), "{drawn}");
    }
    for name in ["fn row(", "fn tile(", "fn small("] {
        let drawn = section(PLAYING, name, "\n}");
        assert!(
            !drawn.contains("on_click") && !drawn.contains("cursor_pointer"),
            "{name}"
        );
        assert!(drawn.contains("playing.title.clone()"), "{name}");
    }
}

/// F521: the music and the video are both drawn, and told apart by GPUI: two
/// elements of the same name would share their state.
#[test]
fn the_music_and_the_video_are_both_drawn() {
    let render = section(CALL, "fn render(", "\n}");
    assert!(render.contains("call.music_banner()") && render.contains("call.video_bar()"));
    for name in ["fn rows(", "fn tile(", "fn small("] {
        let drawn = section(PLAYING, name, "\n}");
        assert!(drawn.contains("kind_id(playing.kind)"), "{name}");
    }
    let banner = section(PLAYBACK, "fn banner<'a>(", "\n}");
    assert!(banner.contains("kind_id(view.playing.kind)"));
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

/// F517, F533: the results take room over the field, in the flow of the chat,
/// where no player is: nothing of them floats.
#[test]
fn the_results_float_over_nothing() {
    let entry = section(COMPOSER, "fn open_entry(", "\n}");
    let lookup = entry.find("lookup::render(view, ctx)").expect("results");
    let field = entry
        .find("suggestions(&composer.suggestions")
        .expect("field");
    assert!(lookup < field);
    for floats in [".absolute()", "deferred", "anchored", ".occlude()"] {
        assert!(!LOOKUP.contains(floats), "{floats}");
    }
}

/// F517: titles and names are drawn as they are, and a row launches.
#[test]
fn a_result_is_drawn_as_it_is() {
    assert!(!LOOKUP.contains("rich_text::"));
    let row = section(LOOKUP, "fn row(", "\n}");
    assert!(row.contains("one_line(result.title.clone())"));
    assert!(row.contains("one_line(result.details.clone())"));
    assert!(row.contains("on_click_here(result.intent.clone())"));
    let root = include_str!("../../root.rs");
    assert!(root.contains("set_list_open(chat.composer.arrows_choose())"));
}

/// F533, F549: the notice of the lost music has its strip, above the video.
#[test]
fn the_lost_music_never_goes_over_a_video() {
    let render = section(CALL, "fn render(", "\n}");
    let strip = render
        .find("playback::music_lost(view, ctx)")
        .expect("strip");
    assert!(strip < render.find(".child(body.").expect("body"));
    // While the player is there, it takes the place of the title instead.
    assert!(render.contains("lost.filter(|_| !call.seats_the_player())"));
    let header = section(CALL, "fn header(", "\n}");
    assert!(header.contains("lost.filter(|_| call.seats_the_player())"));
    assert!(header.contains("playback::music_lost_line(lost, ctx)"));
    for name in ["fn music_lost(", "fn music_lost_line("] {
        let notice = section(PLAYBACK, name, "\n}");
        assert!(notice.contains("view.text.clone()"), "{name}");
        assert!(notice.contains("lost_notice("), "{name}");
    }
    assert!(section(PLAYBACK, "fn lost_notice(", "\n}").contains("view.close.clone()"));
}

/// F546: the "Server" tab draws the state of the music program, fault included.
#[test]
fn the_admin_sees_the_music_program() {
    let admin = include_str!("../admin.rs");
    let tab = section(admin, "fn server_tab(", "\n}");
    assert!(tab.contains("music_program(view, ctx)"));
    let block = section(admin, "fn music_program(", "\n}");
    assert!(block.contains("view.lines") && block.contains("view.fault"));
}
