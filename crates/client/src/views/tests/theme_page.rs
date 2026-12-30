//! The themes in the "Appearance" tab, checked on the text of the views (the
//! client has no rendering in tests); what they show is tested in
//! `client-core`.

use super::section;

const PAGE: &str = include_str!("../themes.rs");
const NOTICE: &str = include_str!("../theme_notice.rs");
const PREVIEW: &str = include_str!("../theme_preview.rs");

/// F494: a dropdown, and one preview beside it.
#[test]
fn the_themes_are_a_menu_with_one_preview() {
    assert!(PAGE.contains("select(&view.theme, ctx)"));
    assert_eq!(PAGE.matches("theme_preview::render(").count(), 1);
    let tab = include_str!("../appearance.rs");
    assert!(tab.contains("themes::render(view, ctx, cx)"));
}

/// F494, F502: the preview draws the backdrop of the window, image included,
/// and draws again with it: the backdrop alone gives its images back.
#[test]
fn the_preview_draws_the_backdrop_of_the_window() {
    assert!(PREVIEW.contains("ctx.backdrop.read(cx).miniature("));
    assert!(section(PREVIEW, ".relative()", ".child(sample").contains(".overflow_hidden()"));
    let root = include_str!("../../root.rs");
    assert!(root.contains("cx.observe(&backdrop, Self::backdrop_drawn)"));
    let backdrop = include_str!("../../backdrop.rs");
    let still = section(backdrop, "fn still(", "\n    }");
    assert!(still.contains("picture: picture.zip(paint.veil)"));
}

/// F500: a long list has a height of its own and scrolls there, whatever the
/// page; its rows do not shrink to fit.
#[test]
fn a_long_list_scrolls_by_itself() {
    let list = section(NOTICE, "fn scrolling(", "\n}");
    for needed in [
        "rows.len() > SHORT_LIST",
        ".max_h(t.size.settings_list)",
        ".overflow_y_scroll()",
        "cx.stop_propagation()",
    ] {
        assert!(list.contains(needed), "{needed}");
    }
    assert!(section(NOTICE, "fn line(", "\n}").contains(".flex_none()"));
    assert!(section(NOTICE, "pub(crate) fn render(", "\n}").contains("scrolling("));
    assert!(section(PAGE, "fn imported(", "\n}").contains("theme_notice::scrolling("));
}

/// F503: one file, from the picker of the system; no second import while one
/// is in progress.
#[test]
fn an_import_starts_from_one_file() {
    let choice = section(PAGE, "fn choice(", "\n}");
    assert!(choice.contains("pick_file(ctx.intents.clone()"));
    assert!(choice.contains("ThemeIntent::Import(file)"));
    assert!(choice.contains("(!importing).then_some(pick)"));
    let picker = section(include_str!("../profile/photo.rs"), "fn pick_file(", "\n}");
    assert!(picker.contains("multiple: false") && picker.contains("directories: false"));
}

/// F504, F570: each imported theme has its trash, readable or not.
#[test]
fn each_imported_theme_can_be_removed() {
    let rows = section(PAGE, "fn imported(", "\n}");
    assert!(rows.contains("theme.remove.as_ref()"));
    assert!(rows.contains("confirm(view, Look::Trash, ctx.intents, t)"));
    assert!(rows.contains("theme.problem(ctx.lang)"));
}

/// F498: the box of the tab.
#[test]
fn the_fixed_backdrop_is_a_box_of_the_tab() {
    assert!(section(PAGE, "\"fixed-backdrop\"", "))").contains("fixed.intent.clone()"));
}

/// F510: so is "Ignore server themes", drawn like the others.
#[test]
fn ignoring_the_server_themes_is_a_box_of_the_tab() {
    let ignore = section(PAGE, "\"ignore-server-themes\"", "))");
    assert!(ignore.contains("&ignore.label") && ignore.contains("ignore.on"));
    assert!(ignore.contains("ignore.intent.clone()"));
    assert!(PAGE.contains("&view.ignore_server_themes"));
}

/// F494, F504: a long name ends with an ellipsis, closed, in the list and in
/// the rows; a greyed value has its reason whole, and no click.
#[test]
fn a_long_or_greyed_name_stays_in_its_row() {
    let select = include_str!("../select.rs");
    assert!(section(select, "fn closed(", "\n}").contains("one_line(view.value.clone())"));
    let value = section(select, "fn value(", "\n}");
    assert!(value.contains("one_line(option.label.clone())"));
    assert!(value.contains("caption(why.clone(), t).flex_none()"));
    let greyed = value.find("if option.intent.is_err() {").expect("greyed");
    assert!(value.find(".on_click(").expect("click") > greyed);
    assert!(value.find(".on_mouse_move(").expect("hover") > greyed);
    assert!(section(PAGE, "fn imported(", "\n}").contains("one_line(theme.label(ctx.lang))"));
}
