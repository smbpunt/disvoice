//! Commandes compactes : puces (petits boutons à choix), onglets, bascule,
//! curseur à segments et barre de niveau. Elles dessinent ce que le modèle
//! a calculé et transmettent les clics ; le style vient du thème.

use disvoice_client_core::app::{Intent, LevelView, SliderView, Step};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};

use super::Ctx;
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::Theme;

/// Puce : petit bouton ; `active` la met en avant (bouton plein) ;
/// inactive sans gestionnaire.
pub(crate) fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let (background, text, border) = if active {
        (c.solid, c.on_solid, c.solid)
    } else {
        (c.field, c.text, c.border_strong)
    };
    let base = div()
        .id(id.into())
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .child(label.into());
    let (hover, disabled) = (t.opacity.hover, t.opacity.disabled);
    match on_click {
        Some(handler) => base
            .cursor_pointer()
            .hover(move |style| style.opacity(hover))
            .on_click(handler),
        None => base.opacity(disabled),
    }
}

/// Puce d'une action risquée (raccrocher, supprimer).
pub(crate) fn danger_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    chip(id, label, false, Some(on_click), t)
        .bg(t.color.danger)
        .border_color(t.color.danger)
        .text_color(t.color.on_danger)
}

/// Barre d'onglets : les onglets côte à côte dans un cadre translucide.
pub(crate) fn tab_bar(t: &Theme) -> Div {
    div()
        .flex()
        .gap(t.space.xs)
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
}

/// Onglet d'une barre ; l'onglet ouvert est plein.
pub(crate) fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    t: &Theme,
) -> Stateful<Div> {
    let c = &t.color;
    let hover = c.hover;
    div()
        .id(id.into())
        .px(t.space.x2l)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .text_size(t.text.md)
        .cursor_pointer()
        .map(|tab| {
            if active {
                tab.bg(c.solid)
                    .text_color(c.on_solid)
                    .font_weight(t.weight.semibold)
            } else {
                tab.text_color(c.secondary)
                    .font_weight(t.weight.medium)
                    .hover(move |style| style.bg(hover))
            }
        })
        .child(label.into())
        .on_click(on_click)
}

/// Bascule avec son libellé.
pub(crate) fn toggle(
    id: impl Into<ElementId>,
    label: &str,
    on: bool,
    intent: Intent,
    ctx: &Ctx,
) -> impl IntoElement {
    let t = ctx.theme;
    let (width, height) = t.size.switch;
    let knob = height - t.space.xs;
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(t.space.md)
        .cursor_pointer()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .when(on, |track| track.justify_end())
                .w(width)
                .h(height)
                .px(t.space.hair)
                .rounded_full()
                .bg(if on { t.color.accent } else { t.color.selected })
                .child(
                    div()
                        .size(knob)
                        .rounded_full()
                        .bg(t.color.on_accent)
                        .shadow(vec![t.shadow.card.clone()]),
                ),
        )
        .child(SharedString::from(label.to_owned()))
        .on_click(ctx.intents.on_click(intent))
}

/// Curseur : libellé, valeur, cases cliquables et pas de part et
/// d'autre. Nombre de cases et cases allumées viennent du modèle (F155).
pub(crate) fn slider(view: &SliderView, id: &str, intents: &Intents, t: &Theme) -> Div {
    let segments = (0..view.cells).map(|index| {
        div()
            .id(SharedString::from(format!("{id}-{index}")))
            .flex_1()
            .h(t.size.slider)
            .rounded(t.radius.xs)
            .cursor_pointer()
            .bg(if index < view.lit {
                t.color.accent
            } else {
                t.color.selected
            })
            .on_click(intents.on_click(Intent::Slide(view.slider, index)))
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            div()
                .flex()
                .justify_between()
                .child(caption(view.label.to_uppercase(), t))
                .child(caption(view.value.clone(), t)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.xs)
                .child(chip(
                    SharedString::from(format!("{id}-down")),
                    "−",
                    false,
                    Some(intents.on_click(Intent::Nudge(view.slider, Step::Down))),
                    t,
                ))
                .children(segments)
                .child(chip(
                    SharedString::from(format!("{id}-up")),
                    "+",
                    false,
                    Some(intents.on_click(Intent::Nudge(view.slider, Step::Up))),
                    t,
                )),
        )
}

/// Niveau du micro en direct, avec le seuil marqué (F20).
pub(crate) fn meter(level: Option<&LevelView>, threshold: u16, t: &Theme) -> Div {
    let fraction = |permille: u16| relative(f32::from(permille) / 1000.);
    let fill = level.map(|level| {
        let color = if level.above_threshold {
            t.color.online
        } else {
            t.color.muted
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(fraction(level.permille))
            .rounded(t.radius.xs)
            .bg(color)
    });
    div()
        .relative()
        .w_full()
        .h(t.size.meter)
        .rounded(t.radius.xs)
        .bg(t.color.selected)
        .children(fill)
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(t.size.caret)
                .left(fraction(threshold))
                .bg(t.color.text),
        )
}
