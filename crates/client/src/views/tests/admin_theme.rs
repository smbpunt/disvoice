//! The "Theme" tab of the admin menu (F506), checked on the text of the views
//! (the client has no rendering in tests); what it shows is tested in
//! `client-core`.

use super::section;

const TAB: &str = include_str!("../admin_theme.rs");
const PREVIEW: &str = include_str!("../theme_preview.rs");
const BACKDROP: &str = include_str!("../../backdrop.rs");
const PREVIEWED: &str = include_str!("../../backdrop/previewed.rs");

/// F506: a tab of the admin menu, nowhere else.
#[test]
fn the_theme_is_a_tab_of_the_admin_menu() {
    let menu = include_str!("../admin.rs");
    assert!(menu.contains("admin_theme::theme_tab(theme, ctx, cx)"));
    assert!(include_str!("../admin_nav.rs").contains("\"tab-theme\""));
}

/// F500, F506: what is said and previewed is drawn as in "Appearance"; the
/// answers are those of the model.
#[test]
fn the_tab_draws_what_the_model_says() {
    for needed in [
        "theme_notice::render(notice, ctx)",
        "theme_preview::render_other(preview, ctx, cx)",
        "pick_file(ctx.intents.clone()",
        "ServerThemeIntent::Choose(server, file)",
        "view.choosable.then_some(pick)",
    ] {
        assert!(TAB.contains(needed), "{needed}");
    }
    let notice = include_str!("../theme_notice.rs");
    assert!(notice.contains("on_click(notice.give_up.clone())"));
}

/// F506: the theme previewed is drawn with its own values, and applied to
/// nothing.
#[test]
fn the_preview_applies_nothing() {
    let other = section(PREVIEW, "fn render_other(", "\n}");
    assert!(other.contains("Theme::new(&preview.theme)"));
    assert!(!PREVIEW.contains("theme::apply("));
}

/// The images of the theme previewed are never those of the backdrop too: each
/// is given back once, by the backdrop.
#[test]
fn a_previewed_image_is_in_one_place() {
    let shown = section(PREVIEWED, "fn show_previewed(", "\n    }");
    assert!(shown.contains("self.prepared.get(paint).is_none()"));
    assert!(shown.contains("self.pictures.get(picture).is_none()"));
    assert!(shown.contains("release("));
    let follow = section(BACKDROP, "fn follow(", "\n    }");
    let applied = follow.find("self.show_picture(").expect("applied");
    let previewed = follow.find("self.show_previewed(").expect("previewed");
    assert!(applied < previewed);
}

mod placed;
