//! What the views draw of the playback of a voice channel (F517, F527 to
//! F529, F546, F549), checked on their text (the client has no rendering in tests).

use super::section;

const CALL: &str = include_str!("../call.rs");
const PLAYBACK: &str = include_str!("../playback.rs");
const PLAYING: &str = include_str!("../playing.rs");
const MUSIC_CARD: &str = include_str!("../music_card.rs");
const QUEUE: &str = include_str!("../queue.rs");
const ROW: &str = include_str!("../queue/row.rs");
const DRAG: &str = include_str!("../queue/drag.rs");
const LOOKUP: &str = include_str!("../lookup.rs");
const COMPOSER: &str = include_str!("../composer.rs");

/// F527, F528: the call has neither the banner of the video nor the card of the
/// music in its flow, and nothing of what plays floats there.
#[test]
fn nothing_of_what_plays_goes_over_a_video() {
    for source in [
        CALL,
        include_str!("../mosaic.rs"),
        include_str!("../video_tile.rs"),
        include_str!("../player.rs"),
    ] {
        assert!(!source.contains("banner(") && !source.contains("music_card::"));
    }
    for source in [PLAYBACK, PLAYING, QUEUE, ROW, DRAG, MUSIC_CARD] {
        assert!(!source.contains(".absolute()") && !source.contains("deferred"));
    }
}

/// F527: beside the participants wherever they are drawn, tagged as a bot, and
/// a click anywhere on it opens its card.
#[test]
fn the_music_is_beside_the_participants_and_opens_its_card() {
    for (source, drawn) in [
        (CALL, "playing::tile(music, false, ctx)"),
        (
            include_str!("../webcam.rs"),
            "playing::tile(music, true, ctx)",
        ),
        (include_str!("../call_row.rs"), "playing::small(music, ctx)"),
        (
            include_str!("../channels.rs"),
            "playing::rows(channel, ctx)",
        ),
    ] {
        assert!(source.contains(drawn), "{drawn}");
    }
    for name in ["fn music_row(", "fn tile(", "fn small("] {
        let drawn = section(PLAYING, name, "\n}");
        assert!(drawn.contains("on_open_music(music)"), "{name}");
        assert!(drawn.contains("cursor_pointer()"), "{name}");
        assert!(drawn.contains("playing.title.clone()"), "{name}");
    }
    for name in ["fn music_row(", "fn under(", "fn small("] {
        assert!(section(PLAYING, name, "\n}").contains("tag(ctx)"), "{name}");
    }
    let video = section(PLAYING, "fn video_row(", "\n}");
    assert!(video.contains("playing.title.clone()"));
    assert!(!video.contains("on_click") && !video.contains("cursor_pointer"));
}

/// F521: the music and the video of a channel are told apart by GPUI: two
/// elements of the same name would share their state. So are two cards of the
/// music on screen together.
#[test]
fn what_is_drawn_together_has_its_own_names() {
    let rows = section(PLAYING, "fn rows(", "\n}");
    assert!(rows.contains("-music\"") && rows.contains("-video\""));
    let spots = ["Spot(\"floating\")", "Spot(\"column\")", "Spot(\"queue\")"];
    for spot in spots {
        assert_eq!(MUSIC_CARD.matches(spot).count(), 1, "{spot}");
    }
    for name in ["toggle", "next", "queue", "close", "position", "volume"] {
        let id = format!("spot.id(\"{name}\")");
        assert_eq!(MUSIC_CARD.matches(&id).count(), 1, "{name}");
    }
}

/// F527, F564: the card draws what the view gives, its buttons take the
/// keyboard, and a greyed "Reprendre" takes neither click nor keyboard.
#[test]
fn the_card_of_the_music_draws_what_it_is_given() {
    let body = section(MUSIC_CARD, "fn body(", "\n}");
    for drawn in ["view.playing.title", "view.state", "progress(", "buttons("] {
        assert!(body.contains(drawn), "{drawn}");
    }
    assert!(section(MUSIC_CARD, "fn header(", "\n}").contains("view.requester.clone()"));
    assert!(section(MUSIC_CARD, "fn volume(", "\n}").contains("slider::reachable("));
    assert!(section(MUSIC_CARD, "fn progress(", "\n}").contains("track(bar,"));
    for name in ["fn buttons(", "fn queue_button("] {
        assert!(
            section(MUSIC_CARD, name, "\n}").contains("by_tab("),
            "{name}"
        );
    }
    assert!(section(MUSIC_CARD, "fn header(", "\n}").contains("by_tab(cross"));
    let toggle = section(MUSIC_CARD, "fn toggle(", "\n}");
    let greyed = section(toggle, "None =>", ",");
    assert!(greyed.contains("opacity(t.opacity.disabled)"));
    assert!(!greyed.contains("by_tab") && !greyed.contains("on_click"));
}

/// F528: every button and every bar that can be moved takes the keyboard.
#[test]
fn the_banner_and_the_queue_are_reached_by_tab() {
    for name in ["fn button(", "fn speed(", "fn queue_button("] {
        assert!(section(PLAYBACK, name, "\n}").contains("by_tab("), "{name}");
    }
    let progress = section(PLAYBACK, "fn track(", "\n}");
    assert!(progress.contains("if bar.movable") && progress.contains("slider::still("));
    assert!(section(QUEUE, "fn title(", "\n}").contains("by_tab(close, t)"));
    let buttons = section(QUEUE, "fn buttons(", "\n}");
    assert!(buttons.contains("by_tab(chip("));
    // The component takes the keyboard: see `gestures`.
    assert!(buttons.contains("confirm(view, Look::Named, ctx.intents, t)"));
    assert!(section(ROW, "fn remove(", "\n}").contains("cross(id, "));
    let controls = include_str!("../controls.rs");
    let cross = section(controls, "fn cross(", "\n}");
    assert!(cross.contains("by_tab(button, t)"));
    // The frame of the keyboard colours a border that is always there.
    assert!(cross.contains(".border(t.size.border)"));
    let by_tab = section(controls, "fn by_tab(", "\n}");
    assert!(by_tab.contains(".tab_index(0)") && by_tab.contains("keep_focus"));
    let keyboard = include_str!("../../root/keyboard.rs");
    // Under a window nothing is: see `tab_moves` in `client-core`.
    assert!(keyboard.contains(".when(view.tab_moves(), "));
}

/// F589: in a text channel alone, Tab stays in the composer, although the root
/// reaches the house: with nothing to come back by, Enter would leave the
/// server.
#[test]
fn tab_stays_in_the_composer_of_a_channel_alone() {
    let keyboard = include_str!("../../root/keyboard.rs");
    let leaves = section(keyboard, "let leaves =", ";");
    assert!(leaves.contains("self.view.reached_by_tab()"));
    assert!(!leaves.contains("tab_moves"));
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
    let admin = include_str!("../admin_server.rs");
    let tab = section(admin, "fn server_tab(", "\n}");
    assert!(tab.contains("music_program(view, ctx)"));
    let block = section(admin, "fn music_program(", "\n}");
    assert!(block.contains("view.lines") && block.contains("view.fault"));
}

/// F528, F562: only the rows on screen are built, each named by its item, and
/// only those of whoever may change the order are dragged.
#[test]
fn a_long_queue_is_drawn_by_its_visible_rows() {
    let rows = section(QUEUE, "fn rows(", "\n}");
    assert!(rows.contains("uniform_list(") && rows.contains("items.get(range)"));
    assert!(rows.contains("if movable {"));
    assert!(section(ROW, "fn row(", "\n}").contains("queue-item-{}\", item.entry"));
    let movable = section(DRAG, "fn movable(", "\n}");
    for part in ["queue_drop_side(", "id.dropped(dragged.entry, onto)"] {
        assert!(movable.contains(part), "{part}");
    }
    // Let go beyond the rows, it goes to that end.
    assert!(section(QUEUE, "fn list(", "\n}").contains(".on_drop(drag::dropped_beyond("));
}

/// F567: no pictogram before a title of the queue, that of the video that plays
/// included; the bar of the video keeps its own. A row has a tooltip only when
/// the system asks for fewer animations.
#[test]
fn the_titles_of_a_queue_have_no_pictogram() {
    for source in [QUEUE, ROW, DRAG, PLAYBACK] {
        assert!(!source.contains("pictogram("));
    }
    assert!(include_str!("../video_bar.rs").contains("pictogram("));
    let row = section(ROW, "fn row(", "\n}");
    assert_eq!(row.matches(".tooltip(").count(), 1);
    let reduced = row.find(".when(motion == MotionPreference::Reduced");
    assert!(reduced.expect("condition") < row.find(".tooltip(").expect("tooltip"));
}

/// F539: the way to the video is the same wherever its message is shown; its
/// click never reaches the row, which would jump to the message.
#[test]
fn the_way_to_the_video_is_drawn_under_each_message() {
    let button = include_str!("../see_video.rs");
    assert!(button.contains("on_click_here(view.intent.clone())"));
    assert!(button.contains("view.label") && button.contains("view.state"));
    for source in [
        include_str!("../note.rs"),
        include_str!("../search_results.rs"),
        include_str!("../pins.rs"),
    ] {
        assert_eq!(source.matches("see_video::render(").count(), 1);
    }
    let layer = include_str!("../player_layer.rs");
    assert!(layer.contains("PlayerCommand::Front(at) => return self.windows.front(*at, cx)"));
}
