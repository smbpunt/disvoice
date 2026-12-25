//! Home (F167 to F171): greeting and last visit, then the ordinary
//! home (figures strip, cards, "On parle de vous") or calm
//! (`home_calm`). Everything is computed by `client-core`; this view only
//! draws. The settings are in the top bar, voice in the
//! call bar (F164, F166).

mod friends;

use disvoice_client_core::app::{BusyHomeView, FigureView, HomePage, HomeView};
use disvoice_client_core::i18n::WelcomeLabel;
use gpui::{
    Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::widgets::{caption, card_surface, panel, two_tone};
use super::{Ctx, home_calm, home_cards};
use crate::theme::Theme;

/// Home screen, when at least one server is added: centered and
/// scrolling.
pub(crate) fn render(home: &HomeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let body = match &home.page {
        HomePage::Busy(busy) => busy_page(home, busy, ctx),
        HomePage::Calm(calm) => home_calm::render(home, calm, ctx),
    };
    // « Amis en ligne », under either home (F372).
    let body = body.children(home.friends.as_ref().map(|view| friends::render(view, ctx)));
    panel(t).flex().flex_1().min_w_0().h_full().child(
        div()
            .id("home-page")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p(t.space.x5l)
            .overflow_y_scroll()
            .track_scroll(&ctx.scrolls.of("home-page"))
            .child(
                body.flex()
                    .flex_col()
                    .gap(t.space.x5l)
                    .w_full()
                    .max_w(t.size.home_page),
            ),
    )
}

/// Ordinary home: greeting, figures, cards and mentions.
fn busy_page(home: &HomeView, busy: &BusyHomeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let greeting = greeting(
        home,
        busy.title.clone(),
        WelcomeLabel::WhatAwaits.text(ctx.lang).into(),
        t.color.accent,
        ctx,
    );
    div()
        .child(greeting)
        .child(figures(&busy.figures, ctx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(t.space.x4l)
                .child(home_cards::servers(&busy.cards, ctx))
                .children(home_cards::mentions(busy, ctx)),
        )
}

/// Two-tone greeting, centered, under the last visit marked with a
/// colored dot `dot`, and the line of unreachable servers.
pub(crate) fn greeting(
    home: &HomeView,
    title: String,
    second: SharedString,
    dot: Hsla,
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.x3l)
        .text_center()
        .children(
            home.last_visit
                .as_ref()
                .map(|text| last_visit(text, dot, t)),
        )
        .child(two_tone(title, second, t.text.display, t).items_center())
        .children(
            home.unreachable
                .as_ref()
                .map(|text| caption(text.clone(), t)),
        )
}

/// "Depuis votre dernier passage · {jour}, {heure}", as a badge.
fn last_visit(text: &str, dot: Hsla, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded_full()
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.card)
        .text_size(t.text.md)
        .text_color(t.color.secondary)
        .child(dot_mark(dot, t))
        .child(SharedString::from(text.to_owned()))
}

/// Small colored dot before a text.
pub(crate) fn dot_mark(color: Hsla, t: &Theme) -> Div {
    div().flex_none().size(t.space.md).rounded_full().bg(color)
}

/// Strip of the five figures (F168); mentions of your name in coral
/// when there are any.
fn figures(figures: &[FigureView], ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    card_surface(t)
        .flex()
        .flex_wrap()
        .children(figures.iter().map(|figure| {
            let color = if figure.alert {
                t.color.accent_text
            } else {
                t.color.text
            };
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(t.space.sm)
                .px(t.space.x4l)
                .py(t.space.x4l)
                .child(
                    div()
                        .text_size(t.text.figure)
                        .font_weight(t.weight.semibold)
                        .text_color(color)
                        .child(SharedString::from(figure.value.to_string())),
                )
                .child(
                    div()
                        .text_size(t.text.lg)
                        .text_color(t.color.secondary)
                        .child(WelcomeLabel::Figure(figure.figure).text(ctx.lang)),
                )
        }))
}
