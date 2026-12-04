//! Commandes compactes : petits boutons, cases à cocher, curseurs à
//! segments et barre de niveau. Elles dessinent ce que le modèle a calculé
//! et transmettent les clics.

use disvoice_client_core::app::{Intent, LevelView, SliderView, Step};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative, rgb,
};

use super::Ctx;
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme;

/// Segments d'un curseur.
const SEGMENTS: u16 = 20;

/// Petit bouton ; `active` le met en avant ; inactif sans gestionnaire.
pub(crate) fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> Stateful<Div> {
    let base = div()
        .id(id.into())
        .px_2()
        .py(px(2.))
        .rounded_md()
        .text_xs()
        .text_color(rgb(if active { 0xffffff } else { theme::TEXT }))
        .bg(rgb(if active {
            theme::ACCENT
        } else {
            theme::HOVER_BG
        }))
        .child(label.into());
    match on_click {
        Some(handler) => base
            .cursor_pointer()
            .hover(|style| style.opacity(0.85))
            .on_click(handler),
        None => base.opacity(0.4),
    }
}

/// Petit bouton d'alerte (micro coupé, suppression).
pub(crate) fn danger_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    chip(id, label, false, Some(on_click)).bg(rgb(theme::DANGER))
}

/// Case à cocher avec son libellé.
pub(crate) fn toggle(
    id: impl Into<ElementId>,
    label: &str,
    on: bool,
    intent: Intent,
    ctx: &Ctx,
) -> impl IntoElement {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .child(
            div()
                .size(px(16.))
                .rounded_sm()
                .border_1()
                .border_color(rgb(theme::MUTED))
                .when(on, |check| check.bg(rgb(theme::ACCENT))),
        )
        .child(SharedString::from(label.to_owned()))
        .on_click(ctx.intents.on_click(intent))
}

/// Curseur : libellé, valeur, segments cliquables et pas de part et
/// d'autre.
pub(crate) fn slider(view: &SliderView, id: &str, intents: &Intents) -> Div {
    let segments = (0..SEGMENTS).map(|index| {
        let permille = index * 1000 / (SEGMENTS - 1);
        div()
            .id(SharedString::from(format!("{id}-{index}")))
            .flex_1()
            .h(px(10.))
            .rounded_sm()
            .cursor_pointer()
            .bg(rgb(if permille <= view.permille {
                theme::ACCENT
            } else {
                theme::INPUT_BG
            }))
            .on_click(intents.on_click(Intent::Slide(view.slider, permille)))
    });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .justify_between()
                .child(caption(view.label.to_uppercase()))
                .child(caption(view.value.clone())),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(chip(
                    SharedString::from(format!("{id}-down")),
                    "−",
                    false,
                    Some(intents.on_click(Intent::Nudge(view.slider, Step::Down))),
                ))
                .children(segments)
                .child(chip(
                    SharedString::from(format!("{id}-up")),
                    "+",
                    false,
                    Some(intents.on_click(Intent::Nudge(view.slider, Step::Up))),
                )),
        )
}

/// Niveau du micro en direct, avec le seuil marqué (F20).
pub(crate) fn meter(level: Option<&LevelView>, threshold: u16) -> Div {
    let fraction = |permille: u16| relative(f32::from(permille) / 1000.);
    let fill = level.map(|level| {
        let color = if level.above_threshold {
            theme::ONLINE
        } else {
            theme::MUTED
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(fraction(level.permille))
            .rounded_sm()
            .bg(rgb(color))
    });
    div()
        .relative()
        .w_full()
        .h(px(8.))
        .rounded_sm()
        .bg(rgb(theme::INPUT_BG))
        .children(fill)
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(px(2.))
                .left(fraction(threshold))
                .bg(rgb(theme::TEXT)),
        )
}
