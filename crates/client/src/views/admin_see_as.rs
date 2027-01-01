//! « Voir comme » (F610): the eye of a row, and the page it opens in place of
//! the list of its tab. Two choices, then each action, yes or no and why.

use disvoice_client_core::app::{ActionView, SeeAsView, SeenActionView, SelectView};
use gpui::{
    Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::controls::{by_tab, chip, tool_button};
use super::select::select_in_row;
use super::widgets::{caption, heading};
use crate::icons;

/// The eye of the row `id`.
pub(super) fn eye(id: &str, view: &ActionView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let id = format!("see-as-{id}");
    let selector = id.clone();
    let button = tool_button(SharedString::from(id), icons::SEE_AS, &view.label, t)
        .debug_selector(move || selector)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .on_click(ctx.intents.on_click(view.intent.clone()));
    by_tab(button, t)
}

/// The way back, which answers even while the server is away.
pub(super) fn top(view: &SeeAsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let close = ctx.intents.on_click(view.back.intent.clone());
    let back = chip(
        "see-as-back",
        view.back.label.clone(),
        false,
        Some(close),
        t,
    );
    let back = by_tab(back.debug_selector(|| "see-as-back".into()), t);
    div().flex().flex_none().child(back)
}

/// What it is, the channel and the role or the member, then the answers.
pub(super) fn body(view: &SeeAsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let titles = div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(heading(view.title.clone(), t))
        .child(caption(view.hint.clone(), t).whitespace_normal());
    let choices = div()
        .flex()
        .gap(t.space.md)
        .child(choice("see-as-channel", &view.channel, ctx))
        .child(choice("see-as-subject", &view.subject, ctx));
    let note = view.note.clone();
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(titles)
        .child(choices)
        .child(
            div()
                .flex()
                .flex_col()
                .children(view.actions.iter().map(|action| row(action, ctx)))
                .children(note.map(|note| caption(note, t).whitespace_normal())),
        )
}

/// A choice under its title; the two share the line.
fn choice(name: &'static str, view: &SelectView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .debug_selector(move || name.into())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(t.space.xs)
        .child(caption(view.title.clone(), t).truncate())
        .child(select_in_row(view, ctx))
}

/// An action over why, and the answer at the end of the row.
fn row(view: &SeenActionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let texts = div()
        .debug_selector(|| "seen-reason".into())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(t.text.md)
                .child(SharedString::from(view.name.clone())),
        )
        .child(caption(view.reason.clone(), t).whitespace_normal());
    let color = match view.allowed {
        true => t.color.online_text,
        false => t.color.muted,
    };
    let answer = div()
        .debug_selector(|| "seen-answer".into())
        .flex_none()
        .text_size(t.text.md)
        .font_weight(t.weight.semibold)
        .text_color(color)
        .child(SharedString::from(view.answer.clone()));
    div()
        .debug_selector(|| "seen-action".into())
        .flex()
        .items_center()
        .gap(t.space.md)
        .py(t.space.sm)
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .child(texts)
        .child(answer)
}
