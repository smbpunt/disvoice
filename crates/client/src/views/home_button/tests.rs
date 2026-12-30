//! The top row of a server really laid out by GPUI, at the width of the
//! smallest main window (F589), in a window that is never on screen.

use disvoice_client_core::app::Intent;
use disvoice_client_core::i18n::Lang;
use disvoice_theme::BuiltIn;
use gpui::{
    Bounds, Context, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke,
    Modifiers, ParentElement as _, Pixels, Render, Styled as _, TestAppContext, VisualTestContext,
    Window, div, px,
};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use super::{beside_search, button};
use crate::intents::Intents;
use crate::theme;
use crate::views::top_bar;

/// The row alone, with a search bar of the size of the real one, or none.
struct Row {
    online: bool,
    intents: Intents,
}

impl Render for Row {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        let search = self.online.then(|| {
            div()
                .debug_selector(|| "search".into())
                .w(t.search.bar_width)
                .h(t.size.line)
        });
        let home = button(&self.intents, Lang::Fr, &t);
        div()
            .relative()
            .flex()
            .w(t.size.window_min.0)
            .h(top_bar::height(&t))
            .child(beside_search(home, search, &t))
    }
}

fn row(
    cx: &mut TestAppContext,
    online: bool,
) -> (&mut VisualTestContext, UnboundedReceiver<Intent>) {
    cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
    let (sender, sent) = unbounded_channel();
    let intents = Intents::new(sender);
    let (_, cx) = cx.add_window_view(|_, _| Row { online, intents });
    cx.run_until_parked();
    (cx, sent)
}

fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

/// F589: at 860, the search bar is exactly centred and the house just left of
/// it, at its height, clear of the system buttons of macOS and of the bar
/// clear of those of Windows.
#[gpui::test]
fn the_house_is_left_of_the_centred_search(cx: &mut TestAppContext) {
    let (cx, _sent) = row(cx, true);
    let (home, search) = (bounds(cx, "home"), bounds(cx, "search"));
    let t = cx.update(|_, cx| theme::current(cx));
    assert_eq!(t.size.window_min.0, px(860.));
    assert_eq!(search.center().x, px(430.));
    assert_eq!(home.right(), search.left() - t.space.xl);
    assert_eq!(home.center().y, search.center().y);
    assert_eq!(home.size.width, t.size.home_button);
    assert!(home.top() >= px(0.) && home.bottom() <= top_bar::height(&t));
    #[cfg(target_os = "macos")]
    assert!(home.left() > t.title_bar.traffic_lights_width, "{home:?}");
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let windows = t.size.window_min.0 - theme::CaptionButtons::WINDOWS.width * 3.;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    assert!(search.right() < windows, "{search:?}");
}

/// F589: offline, without a search bar, the house does not move.
#[gpui::test]
fn the_house_keeps_its_place_offline(cx: &mut TestAppContext) {
    let (online, _sent) = row(cx, true);
    let there = bounds(online, "home");
    let (offline, _sent) = row(cx, false);
    assert!(offline.debug_bounds("search").is_none());
    assert_eq!(bounds(offline, "home"), there);
}

/// F165, F589: a click leads home, and so does Enter once Tab reached it.
#[gpui::test]
fn the_house_leads_home_by_click_and_keyboard(cx: &mut TestAppContext) {
    let (cx, mut sent) = row(cx, false);
    let home = bounds(cx, "home");
    cx.simulate_click(home.center(), Modifiers::none());
    assert_eq!(sent.try_recv().ok(), Some(Intent::OpenHome));
    cx.update(|window, _| window.focus_next());
    cx.run_until_parked();
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    assert_eq!(sent.try_recv().ok(), Some(Intent::OpenHome));
}
