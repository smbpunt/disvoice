//! What the views must no longer do, checked on their text: these tests
//! draw nothing (those that do are in `root/tests.rs`).

mod admin_theme;
mod bubbles;
mod launcher;
mod outbound;
mod own_share;
mod playback;
mod theme_page;
mod themes;
mod webcams;

/// R4: the server header no longer has the "Retirer" link; the channels
/// column only removes a server through its menu entry, and
/// "Retirer ce serveur" of the offline screen does not change.
#[test]
fn the_server_header_has_no_remove_link() {
    let channels = include_str!("channels.rs");
    assert!(!channels.contains("RemoveServer"));
    assert!(!channels.contains("\"remove-server\""));
    assert!(channels.contains("item.intent(server.id)"));
    let main_area = include_str!("main_area.rs");
    assert!(main_area.contains("Intent::RemoveServer(offline.server)"));
    assert!(main_area.contains("ServersLabel::RemoveThisServer"));
}

/// R2, R3: the buttons without action have no intent; the − and + of the
/// sliders are gone.
#[test]
fn buttons_without_action_send_nothing() {
    let call = include_str!("call.rs");
    let more = section(call, "\"call-more-options\"", "))");
    assert!(more.contains("None") && !more.contains("Intent"));
    let top_bar = include_str!("top_bar.rs");
    let avatar = section(top_bar, "fn my_avatar", "\n}");
    assert!(!avatar.contains("on_click") && !avatar.contains("Intent"));
    let slider = include_str!("slider.rs");
    assert!(!slider.contains("Nudge"));
    assert!(!slider.contains("\"−\""));
}

/// R3 (F268): the viewer's bar is placed by `viewer_insets`, under the
/// strip that stands for the title bar (a press there moves the window,
/// so "Save as" never got its click), not at the top of the window.
#[test]
fn the_viewer_bar_stays_below_the_title_strip() {
    let viewer = include_str!("image_viewer.rs");
    let render = section(viewer, "pub(crate) fn render", "\n}");
    assert!(render.contains("viewer_insets("));
    // The strip of `top_bar::frame` is `top_bar::height` high.
    assert!(render.contains("top_bar::height(t)"));
    assert!(include_str!("top_bar.rs").contains(".h(height(t))"));
    assert!(render.contains(".top(px(insets.bar_top))"));
    assert!(render.contains(".top(px(insets.stage_inset))"));
    assert!(render.contains(".bottom(px(insets.stage_inset))"));
}

/// F228: GPUI forgets the window control areas of a view it replays. Where
/// the gestures and the buttons of the window are made of them, the top row is
/// never replayed, nor the strip that stands for it over the other panels.
#[test]
fn window_control_areas_are_never_in_a_replayed_view() {
    let controls = include_str!("window_controls.rs");
    let platforms: Vec<_> = controls.split("mod platform {").skip(1).collect();
    assert_eq!(platforms.len(), 3);
    for platform in platforms {
        let areas = platform.contains(".window_control_area(");
        assert_eq!(areas, platform.contains("REPLAYED: bool = false;"));
    }
    let screen = include_str!("../screen.rs");
    assert!(section(screen, "fn top_bar(", "\n    }").contains("if REPLAYED {"));
    let window = section(screen, "fn render(", "\n}");
    assert!(window.contains("views::top_bar::frame(window, t)"));
    let cover = section(screen, "fn cover(", "\n}");
    assert!(
        !cover.contains("frame("),
        "the panel of the cover is replayed"
    );
}

/// B3 (F268): the viewer's picture is given its rectangle in points by
/// `picture_frame`, from the window's size, both on its box and on the
/// image itself. Left to `size_full` in a block, the image took its height
/// from its width (its aspect ratio) and ran off the window.
#[test]
fn the_viewer_picture_is_sized_by_picture_frame() {
    let viewer = include_str!("image_viewer.rs");
    let shown = section(viewer, "fn shown_picture", "\n}");
    assert!(shown.contains("window.viewport_size()"));
    assert!(shown.contains(".picture_frame("));
    assert_eq!(shown.matches(".w(px(width))").count(), 2);
    assert_eq!(shown.matches(".h(px(height))").count(), 2);
    assert!(shown.contains(".left(px(left))") && shown.contains(".top(px(top))"));
    let render = section(viewer, "pub(crate) fn render", "\n}");
    assert!(render.contains("shown_picture(viewer, insets, ctx, window, cx)"));
}

/// R1 (F266): "Attach" is no longer a chip among the draft's files; it is
/// the "+" beside the emoji button.
#[test]
fn attach_is_a_plus_beside_the_emoji_button() {
    let files = include_str!("composer_files.rs");
    assert!(!files.contains("files.attach"));
    let composer = include_str!("composer.rs");
    let tools = section(composer, "fn tools", "\n}");
    assert!(tools.contains("attach_button") && tools.contains("emoji_button"));
}

/// F461, F467: the main window shows a video in one place only, the layer,
/// at the places recorded by the root; each window of its own has the other.
#[test]
fn no_video_is_painted_elsewhere() {
    let mut painting = Vec::new();
    for (name, source) in outbound::sources() {
        let painted = source.contains("show_video(&mut") || source.contains("VideoSurface::new");
        if painted && !name.ends_with("tests.rs") {
            painting.push(name);
        }
    }
    painting.sort();
    let expected = [
        "views/share_window.rs",
        "views/video.rs",
        "views/viewer.rs",
        "views/viewer_window.rs",
    ];
    assert_eq!(painting, expected);
    let layer = include_str!("viewer.rs");
    assert!(layer.contains("view.tiles_on_screen()") && !layer.contains("mosaic()"));
    let root = section(include_str!("mosaic.rs"), "fn place(", "\n}");
    assert!(root.contains("TileStage::Covered => place,"));
}

/// F464: a fullscreen opens on the screen where its video is, separate window
/// or call view, never on the main screen by default; F465: the windows are
/// read as long as a video is watched, the main one included, and what they
/// show is only told to the model.
#[test]
fn a_fullscreen_opens_where_its_video_is() {
    let layer = include_str!("viewer.rs");
    assert!(layer.contains("let main = open_windows::screen(window, cx);"));
    assert!(layer.contains("windows.follow_fullscreen(viewer, &self.videos, main, cx)"));
    let windows = include_str!("open_windows.rs");
    let follow = section(windows, "fn follow_fullscreen(", "\n    }");
    assert!(follow.contains("self.separate.get(&viewer.video)") && follow.contains("None => main"));
    let read = section(windows, "fn changes(", "\n    }");
    for window in ["Main", "Separate", "Fullscreen"] {
        assert!(read.contains(&format!("WindowOf::{window}")), "{window}");
    }
    for (name, source) in outbound::sources() {
        let decides = source.contains("WindowSeen") || source.contains("WindowLook");
        assert!(!decides || name.ends_with("tests.rs"), "{name}");
    }
}

/// F462: a picture keeps its proportions in its tile, whatever the system;
/// F487: the mark goes with the picture, in the call, in its window and in
/// fullscreen, as long as the model says so.
#[test]
fn a_video_keeps_its_proportions_and_carries_its_mark() {
    let video = include_str!("video.rs");
    let render = section(video, "impl Render for VideoSurface", "\n}");
    assert_eq!(render.matches("ObjectFit::Contain").count(), 2);
    assert_eq!(video.matches("ObjectFit::").count(), 2);
    assert!(render.contains("self.slow.then(|| slow_mark("));
    assert!(section(video, "fn slow_mark", "\n}").contains("ViewerLabel::SlowConnection"));
}

/// F462, F463: a tile draws the buttons the model gives it, all of them, with
/// what they send, on one line or stacked; an active one takes the keyboard.
#[test]
fn every_button_of_a_tile_is_drawn_and_reachable() {
    let tile = include_str!("video_tile.rs");
    for version in ["fn labels(", "fn icons("] {
        let drawn = section(tile, version, "\n}");
        assert!(drawn.contains("tile.view.buttons.iter()"), "{version}");
        assert!(drawn.contains("on_click_here(Intent::Video(intent))"));
        assert!(drawn.contains("reachable("), "{version}");
    }
    let reachable = section(tile, "fn reachable", "\n}");
    assert!(reachable.contains("button.intent.is_some()") && reachable.contains(".tab_index(0)"));
    assert!(!tile.contains("VideoIntent::"));
    let stacked = section(tile, "fn over", "\n}");
    assert!(stacked.contains(".flex_wrap()"));
}

/// Text of `source` from `start` up to the first `end` that follows.
fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source.find(start).expect("start");
    let rest = &source[from..];
    &rest[..rest.find(end).expect("end")]
}

/// F272: the confirmations, the result of a cleanup and the rows of a
/// channel wrap or end with an ellipsis instead of leaving their frame.
#[test]
fn admin_texts_wrap_instead_of_overflowing() {
    let modals = include_str!("modals.rs");
    let confirmation = section(modals, "fn confirmation", "\n}");
    for style in [
        ".flex_wrap()",
        ".min_w(t.size.admin_text_min)",
        ".whitespace_normal()",
        ".flex_shrink_0()",
    ] {
        assert!(confirmation.contains(style), "{style}");
    }
    let admin = include_str!("admin.rs");
    assert!(section(admin, "fn confirm(", "\n}").contains("confirmation("));
    let storage = include_str!("admin_storage.rs");
    assert!(section(storage, "fn removal", "\n}").contains("confirmation("));
    let outcome = section(storage, "fn outcome_row", "\n}");
    assert!(outcome.contains(".min_w_0()") && outcome.contains(".flex_shrink_0()"));
    assert!(section(storage, "fn text_line", "\n}").contains(".whitespace_normal()"));
    let lists = include_str!("admin_lists.rs");
    let settings = section(lists, "fn channel_settings", "\n}");
    assert!(settings.contains(".flex_wrap()"));
    // A long category name: bounded, and cut by the dropdown's ellipsis.
    assert!(settings.contains(".max_w(") && settings.contains("&channel.category"));
    let closed = section(include_str!("select.rs"), "fn closed", "\n}");
    assert!(closed.contains("one_line(view.value.clone())"));
    assert!(section(lists, "fn channel_actions", "\n}").contains(".flex_wrap()"));
    let name = section(lists, "fn name_or_rename", "\n}");
    assert!(name.contains(".min_w(ctx.theme.size.admin_text_min / 2.)"));
    assert!(name.contains(".truncate()"));
}
