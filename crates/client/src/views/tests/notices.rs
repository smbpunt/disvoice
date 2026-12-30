//! F559: the information banner, its colors by their values and the rest on its
//! text (the client has no rendering in tests).

use disvoice_client_core::i18n::NoticeKind;
use disvoice_theme::BuiltIn;
use gpui::px;

use super::section;
use crate::theme::built_in;
use crate::views::notice::look;

const NOTICE: &str = include_str!("../notice.rs");
const MAIN_AREA: &str = include_str!("../main_area.rs");
const CALL: &str = include_str!("../call.rs");

/// Green for a success, neutral for an information, red for the two others.
#[test]
fn each_kind_has_its_colors() {
    for theme in [BuiltIn::Light, BuiltIn::Dark] {
        let t = built_in(theme);
        let c = &t.color;
        let drawn = |kind| {
            let look = look(kind, &t);
            (look.ground, look.ink, look.border)
        };
        let green = (c.panel, c.online_text, c.online);
        assert_eq!(drawn(NoticeKind::Success), green);
        assert_eq!(drawn(NoticeKind::Information), (c.panel, c.text, c.border));
        let red = (c.alert, c.on_alert, c.alert);
        assert_eq!(drawn(NoticeKind::Failure), red);
        assert_eq!(drawn(NoticeKind::Important), red);
    }
}

/// One line whatever the text, all of it under the pointer, "Close" on every
/// kind, and the model told of the pointer.
#[test]
fn a_banner_is_one_line_that_closes() {
    let bar = section(NOTICE, "pub(crate) fn bar(", "\n}");
    assert!(bar.contains(".truncate()"));
    assert!(bar.contains(".tooltip(Tooltip::on(side, view.text.clone()))"));
    assert!(bar.contains("ctx.intents.on_click(view.dismiss.clone())"));
    assert!(bar.contains("Intent::HoverNotice(*hovered)"));
    assert!(!bar.contains("match") && !bar.contains("if "), "every kind");
}

/// The administration page has no name of its own: the banner keeps its own
/// when the page opens or closes under the pointer, which then still leaves it.
#[test]
fn the_administration_page_does_not_rename_the_banner() {
    let page = include_str!("../admin.rs");
    let columns = section(page, "fn columns(", "\n}");
    assert!(columns.contains(".key_context(ADMIN_PAGE)") && !columns.contains(".id("));
}

/// "ne font jamais disparaître une vidéo": at 860 × 600 the player has little
/// more than its smallest size. The banner is drawn in the row of the title,
/// which keeps its height, and not above.
#[test]
fn a_banner_leaves_its_room_to_the_video() {
    let above = section(MAIN_AREA, "let said = view.notice", "notice::bar(");
    assert!(above.contains("!view.notice_over_the_call()"));
    let header = section(CALL, "fn header(", "\n}");
    assert!(header.contains(".h(t.size.banner)"));
    assert!(header.contains("row.child(notice::bar(said, TipSide::Above, ctx)"));
    for theme in [BuiltIn::Light, BuiltIn::Dark] {
        let t = built_in(theme);
        // The line height of GPUI is the golden ratio.
        let line = (t.text.md * 1.618).max(t.size.icon);
        let bar = line + t.space.md * 2. + px(2.);
        assert!(bar <= t.size.banner, "{bar:?}");
    }
}
