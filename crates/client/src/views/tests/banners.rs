//! The banners over the columns of a server, checked on their text (F590): one
//! height, so that their lines are level.

use gpui::px;

use super::section;
use crate::theme::built_in;

const CHANNELS: &str = include_str!("../channels.rs");
const CHAT: &str = include_str!("../chat.rs");
const CALL: &str = include_str!("../call.rs");
const NOTIFICATIONS: &str = include_str!("../notifications.rs");

/// F590: the banners of the server, of a channel or private message (one
/// header for both) and of the call view are 68 high, and the menus of the
/// channels column open under it; 12 points are around the picture.
#[test]
fn the_banners_have_one_height() {
    let t = built_in(disvoice_theme::BuiltIn::Dark);
    assert_eq!(t.size.banner, px(68.));
    assert_eq!(t.size.tile + t.space.xl * 2., t.size.banner);
    for (name, source) in [("channels", CHANNELS), ("chat", CHAT), ("call", CALL)] {
        let header = section(source, "fn header(", "\n}");
        assert!(header.contains(".h(t.size.banner)"), "{name}");
    }
    assert!(section(CHANNELS, "fn header(", "\n}").contains(".px(t.space.xl)"));
    assert!(section(CHANNELS, "fn server_menu(", "\n}").contains(".top(t.size.banner)"));
    assert!(section(NOTIFICATIONS, "fn level_menu(", "\n}").contains(".top(t.size.banner)"));
    for source in [CHANNELS, CHAT, CALL, NOTIFICATIONS] {
        assert!(!source.contains("size.header"));
    }
}

/// F590: what the call view puts in its banner still fits, from 79 to 68.
#[test]
fn the_call_banner_cuts_nothing() {
    let t = built_in(disvoice_theme::BuiltIn::Dark);
    // The line height of GPUI is the golden ratio.
    assert!(t.text.call_title * 1.618 <= t.size.banner);
    assert!(t.size.square_button <= t.size.banner);
}

/// F165: « ← Accueil » is in neither the channels column nor the offline
/// screen: the top row has the house, in both states.
#[test]
fn the_house_replaces_the_back_link() {
    for source in [CHANNELS, include_str!("../main_area.rs")] {
        assert!(!source.contains("OpenHome") && !source.contains("back_home"));
    }
    let top_bar = include_str!("../top_bar.rs");
    let render = section(top_bar, "pub(crate) fn render", "\n}");
    assert!(render.contains("TitleBarView::Search(_) => (div(), Some(server_row(Some("));
    assert!(render.contains("TitleBarView::Blank => (div(), Some(server_row(None"));
}
