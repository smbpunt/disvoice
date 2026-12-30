//! What two presses take away (F569, F570): the first one asks, on the
//! button itself, the second one does it. The list gives a [`ConfirmView`];
//! the model holds the delay, the end of the wait and the only one waiting.

use disvoice_client_core::app::{ConfirmView, GestureIntent, Intent};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, Hsla, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::press::pressable;
use crate::icons;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// How the button looks, waiting or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// The trash at the right end of its row, where it puts itself: armed, a red
    /// check at the same place, the question on its left.
    Trash,
    /// Entry of a menu, which changes its text; the menu stays open.
    Entry,
    /// The same with this icon, where the other entries have one.
    IconEntry(&'static str),
    /// Button with a name, which changes its text: « Vider la file ».
    Named,
    /// This icon alone; armed, the question after it: « Expulser ? ».
    Icon(&'static str),
}

/// The button of `view`. Alone in its place, it stays there from one press to
/// the other.
pub(crate) fn confirm(view: &ConfirmView, look: Look, intents: &Intents, t: &Theme) -> Div {
    let place = div().flex().items_center().gap(t.space.sm);
    match look {
        Look::Trash => {
            let drawn = if view.armed {
                icon(icons::CHECK, t.color.danger_text, t)
            } else {
                icon(icons::TRASH, t.color.secondary, t)
            };
            place
                .flex_none()
                .ml_auto()
                .children(view.armed.then(|| question(view, t)))
                .child(press(framed(view, t).child(drawn), look, view, intents, t))
        }
        Look::Icon(path) => {
            let ink = if view.armed {
                t.color.danger_text
            } else {
                t.color.secondary
            };
            let button = framed(view, t)
                .child(icon(path, ink, t))
                .children(view.armed.then(|| question(view, t)));
            place
                .flex_none()
                .child(press(button, look, view, intents, t))
        }
        Look::Entry | Look::IconEntry(_) => {
            let drawn = match look {
                Look::IconEntry(path) => Some(icon(path, t.color.danger_text, t).flex_none()),
                Look::Trash | Look::Entry | Look::Named | Look::Icon(_) => None,
            };
            let entry = framed(view, t)
                .gap(t.space.md)
                .w_full()
                .px(t.space.lg)
                .py(t.space.sm)
                .text_size(t.text.md)
                .text_color(t.color.danger_text)
                .children(drawn)
                .child(SharedString::from(view.text().to_owned()));
            place.child(press(entry, look, view, intents, t))
        }
        Look::Named => {
            let button = framed(view, t)
                .px(t.space.md)
                .py(t.space.hair)
                .border_color(t.color.border_strong)
                .bg(t.color.field)
                .text_color(t.color.text)
                .text_size(t.text.sm)
                .font_weight(t.weight.medium)
                .when(view.armed, |button| button.text_color(t.color.danger_text))
                .child(both_texts(view));
            place
                .flex_none()
                .child(press(button, look, view, intents, t))
        }
    }
}

/// The button before its content: the frame of the keyboard colours its
/// border. Named after what it takes away, never after its rank.
fn framed(view: &ConfirmView, t: &Theme) -> Stateful<Div> {
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("confirm-{:?}", view.target)))
        .debug_selector(|| "confirm".into())
        .flex()
        .items_center()
        .gap(t.space.sm)
        .p(t.space.xs)
        .rounded(t.radius.md)
        .border_color(t.color.transparent)
        .hover(move |style| style.bg(hover))
        .tooltip(Tooltip::text(view.hint.clone()))
}

/// Its two presses, and the one elsewhere that gives it up. A question beside
/// the icon gives its room back when it goes: it waits for the release, so
/// that what is pressed does not move under the pointer. The others keep
/// their size, and a menu closes at the press.
fn press(
    button: Stateful<Div>,
    look: Look,
    view: &ConfirmView,
    intents: &Intents,
    t: &Theme,
) -> Stateful<Div> {
    let button = button.when(view.armed, |button| {
        let (intents, target) = (intents.clone(), view.target.clone());
        let give_up = move || intents.send(Intent::Gesture(GestureIntent::Disarm(target.clone())));
        match look {
            Look::Trash | Look::Icon(_) => {
                let right = give_up.clone();
                button
                    .on_mouse_up_out(MouseButton::Left, move |_, _, _| give_up())
                    .on_mouse_up_out(MouseButton::Right, move |_, _, _| right())
            }
            Look::Entry | Look::IconEntry(_) | Look::Named => {
                button.on_mouse_down_out(move |_, _, _| give_up())
            }
        }
    });
    let arm = Intent::Gesture(GestureIntent::Arm(view.target.clone()));
    pressable(button, arm, intents, t)
}

/// The text of the moment in the room of the longer one: the button has one
/// width, and nothing slides under the pointer between the two presses.
fn both_texts(view: &ConfirmView) -> Div {
    let other = if view.armed {
        &view.label
    } else {
        &view.question
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(SharedString::from(view.text().to_owned()))
        .child(
            div()
                .h_0()
                .invisible()
                .child(SharedString::from(other.clone())),
        )
}

fn question(view: &ConfirmView, t: &Theme) -> Div {
    div()
        .debug_selector(|| "question".into())
        .flex_none()
        .text_size(t.text.sm)
        .text_color(t.color.danger_text)
        .child(SharedString::from(view.question.clone()))
}

fn icon(path: &'static str, ink: Hsla, t: &Theme) -> Svg {
    svg().path(path).size(t.size.icon).text_color(ink)
}
