//! What the views must no longer do, checked on their text: the
//! client has no rendering in tests.

mod outbound;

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
    assert!(section(lists, "fn channel_settings", "\n}").contains(".flex_wrap()"));
    let actions = section(lists, "fn channel_actions", "\n}");
    assert!(actions.contains(".flex_wrap()") && actions.contains(".truncate()"));
    let name = section(lists, "fn name_or_rename", "\n}");
    assert!(name.contains(".min_w(ctx.theme.size.admin_text_min / 2.)"));
    assert!(name.contains(".truncate()"));
}
