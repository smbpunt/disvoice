//! « Voir comme » (F610), really laid out by GPUI where the list of its tab is,
//! in the narrowest window: nothing cut, and what is pressed by the mouse and
//! by the keyboard.

use disvoice_client_core::app::{
    ActionView, Intent, SeeAsView, SeenActionView, SelectOptionView, SelectView,
};
use gpui::{ParentElement as _, Styled as _, TestAppContext, div};

use super::admin_channels::{LONG, bounds, select, within};
use super::admin_parts::{all_within, click, pressed, shown, walk};
use crate::views::{admin, admin_see_as};

fn choice(title: &str) -> SelectView {
    SelectView {
        options: vec![SelectOptionView {
            label: LONG.into(),
            chosen: false,
            intent: Ok(pressed(title)),
        }],
        ..select(title)
    }
}

fn action(name: &str, allowed: bool) -> SeenActionView {
    SeenActionView {
        name: name.into(),
        allowed,
        answer: if allowed { "Oui" } else { "Non" }.into(),
        reason: format!("Il faut {LONG}, {LONG} ou {LONG}, réglé pour tout le serveur."),
    }
}

fn view(note: Option<&str>) -> SeeAsView {
    SeeAsView {
        title: "Voir comme".into(),
        hint: "Rien n'est changé, et personne n'en est averti.".into(),
        back: ActionView {
            label: "Retour à la liste".into(),
            intent: pressed("back"),
        },
        channel: choice("channel"),
        subject: choice("subject"),
        actions: match note {
            Some(_) => Vec::new(),
            None => vec![action("Parler", true), action(LONG, false)],
        },
        note: note.map(str::to_owned),
    }
}

/// F610: the choices share their line, each reason wraps beside its answer,
/// however long the names are.
#[gpui::test]
fn nothing_is_cut(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, |ctx| admin_see_as::body(&view(None), ctx));
    all_within(
        cx,
        &[
            "see-as-channel",
            "see-as-subject",
            "seen-action",
            "seen-answer",
        ],
    );
    let (channel, subject) = (bounds(cx, "see-as-channel"), bounds(cx, "see-as-subject"));
    assert_eq!(channel.top(), subject.top());
    assert!(channel.right() < subject.left());
    let (row, reason) = (bounds(cx, "seen-action"), bounds(cx, "seen-reason"));
    within(reason, row, "reason");
    assert!(reason.right() < bounds(cx, "seen-answer").left());
    assert!(reason.top() >= row.top() && reason.bottom() <= row.bottom());
}

/// F610, F572: the way back by the mouse and by Tab, the two choices; the answers
/// are only read.
#[gpui::test]
fn what_is_pressed(cx: &mut TestAppContext) {
    let back: Intent = pressed("back");
    for note in [None, Some("Lecture des droits…")] {
        let mut cx = cx.clone();
        let mut rig = shown(&mut cx, move |ctx| {
            div()
                .child(admin_see_as::top(&view(note), ctx))
                .child(admin_see_as::body(&view(note), ctx))
        });
        assert_eq!(click(&mut rig, "see-as-back"), [pressed("back")]);
        for (name, title) in [("see-as-channel", "channel"), ("see-as-subject", "subject")] {
            let opened = click(&mut rig, name);
            assert_eq!(opened, [choice(title).opening().expect("a choice")]);
        }
        assert!(walk(&mut rig).contains(&back));
        assert_eq!(rig.1.debug_bounds("seen-action").is_some(), note.is_none());
    }
}

/// F610: a page longer than the window scrolls: its panel stays in it.
#[gpui::test]
fn a_long_page_scrolls(cx: &mut TestAppContext) {
    let (_, cx) = shown(cx, |ctx| {
        let mut long = view(None);
        long.actions = vec![action("Parler", true); 10];
        div()
            .flex()
            .flex_col()
            .h_full()
            .child(admin::see_as_page(&long, ctx))
    });
    let channel = bounds(cx, "see-as-channel");
    assert!(channel.top() > bounds(cx, "settings").top(), "from its top");
}
