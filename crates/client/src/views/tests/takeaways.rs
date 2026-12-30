//! What a screen takes away: the crosses, in one press (F571), and where the
//! trashes and the pencils of the two components are drawn (F570, F587).

use disvoice_client_core::app::Intent;
use disvoice_theme::BuiltIn;
use gpui::{
    Context, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    ParentElement as _, Render, TestAppContext, Window, div,
};
use tokio::sync::mpsc::unbounded_channel;

use crate::intents::Intents;
use crate::theme;
use crate::views::controls::cross;

/// A cross, alone.
struct Crossed(Intents);

impl Render for Crossed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_click = self.0.on_click(Intent::OpenHome);
        let t = theme::current(cx);
        div().child(cross("cross", "Retirer", on_click, &t).debug_selector(|| "cross".into()))
    }
}

/// F571, F572: a cross acts at the first press, once, by a click or by Enter
/// held on it.
#[gpui::test]
fn a_cross_acts_in_one_press(cx: &mut TestAppContext) {
    cx.update(|cx| theme::install(BuiltIn::Dark.theme().unwrap().into(), cx));
    let (sender, mut out) = unbounded_channel();
    let (_, cx) = cx.add_window_view(|_, _| Crossed(Intents::new(sender)));
    cx.run_until_parked();
    let at = cx.debug_bounds("cross").expect("drawn").center();
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(out.try_recv().ok(), Some(Intent::OpenHome));
    cx.update(|window, _| window.focus_next());
    let keystroke = Keystroke::parse("enter").unwrap();
    for is_held in [false, true] {
        let keystroke = keystroke.clone();
        cx.simulate_event(KeyDownEvent { keystroke, is_held });
    }
    cx.simulate_event(KeyUpEvent { keystroke });
    assert_eq!(out.try_recv().ok(), Some(Intent::OpenHome));
    assert!(out.try_recv().is_err(), "once each");
}

/// F571: what is taken away in one click has the cross, where it was a text.
#[test]
fn what_goes_in_one_click_has_a_cross() {
    let files = include_str!("../composer_files.rs");
    for (code, id) in [
        (files, "draft-file-{:?}"),
        (files, "edit-file-{}"),
        (include_str!("../shortcuts.rs"), "shortcut-clear-{index}"),
    ] {
        let before = code.split(id).next().expect("a cross");
        let call = before.rsplit(".child(").next().expect("a child");
        assert!(call.trim_start().starts_with("cross("), "{id}");
    }
    let gifs = include_str!("../admin_gifs.rs");
    assert!(gifs.contains("cross(\"clear-gif-imports\", "));
    assert!(gifs.contains("cross(\"clear-gif-search\", "));
    assert!(include_str!("../queue/row.rs").contains("cross(id, "));
}

/// F570, F587: each screen draws its trashes and its pencil with the
/// components, and what keeps Tab has its context (F572).
#[test]
fn each_screen_draws_its_gestures_with_the_components() {
    let card = include_str!("../member_card.rs");
    for drawn in [
        "card.remove_photo.as_ref()",
        "card.remove_tagline.as_ref()",
        "link.remove.as_ref()",
        "&card.nickname",
        "Look::Icon(icons::KICK)",
        "key_context(MEMBER_CARD)",
    ] {
        assert!(card.contains(drawn), "{drawn}");
    }
    // What goes from beside the composer gives it the keyboard back.
    let root = include_str!("../../root.rs");
    let lost = super::section(root, "cx.on_focus_lost(", "}));");
    assert!(lost.contains("root.view.focus == Some(Field::Composer)"));
    assert!(lost.contains("root.pending_focus = "));
    let dialog = include_str!("../server_photo.rs");
    assert!(dialog.contains("view.remove.as_ref()"));
    assert!(dialog.contains("key_context(SERVER_PHOTO)"));
    assert!(include_str!("../profile/photo.rs").contains("view.remove.as_ref()"));
    let menu = include_str!("../message_actions.rs");
    assert!(menu.contains("ActionEffect::Confirm(view) =>"));
    assert!(include_str!("../members.rs").contains("confirm(remove, Look::Entry"));
}
