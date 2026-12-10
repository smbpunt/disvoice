//! Pastilles des réactions sous un message (F206) : la mienne mise en
//! avant, un clic qui ajoute ou retire (F207), et l'infobulle « qui a
//! réagi » au survol, avec « Retirer » pour un admin (F208, F210). Le
//! contenu de l'infobulle vient du modèle : le survol ne fait que
//! l'ouvrir et la fermer.

use disvoice_client_core::app::{ChipView, ReactionsView, TipView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Corner, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, anchored, deferred, div,
};

use super::message::Painter;
use super::widgets::{TIP_LAYER, link, raised};

/// Rangée des pastilles d'un message ; rien sans réaction.
pub(crate) fn chips(
    id: impl std::fmt::Display,
    view: &ReactionsView,
    ctx: &Painter<'_>,
) -> Option<Div> {
    if view.chips.is_empty() {
        return None;
    }
    let t = ctx.theme;
    let key = id.to_string();
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.xs)
            .pt(t.space.xs)
            .children(view.chips.iter().map(|chip| chip_view(&key, chip, ctx))),
    )
}

fn chip_view(key: &str, chip: &ChipView, ctx: &Painter<'_>) -> AnyElement {
    let t = ctx.theme;
    let (background, border, text) = if chip.mine {
        (t.color.selected, t.color.accent, t.color.accent_text)
    } else {
        (t.color.field, t.color.border, t.color.secondary)
    };
    let intents = ctx.intents.clone();
    let (enter, leave) = (chip.enter.clone(), chip.leave.clone());
    div()
        .id(SharedString::from(format!(
            "reaction-{key}-{}",
            chip.emoji.as_str()
        )))
        .relative()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .cursor_pointer()
        .hover(|style| style.border_color(t.color.border_strong))
        .child(div().text_size(t.text.md).child(chip.emoji.as_str()))
        .child(
            div()
                .text_size(t.text.xs)
                .font_weight(t.weight.semibold)
                .text_color(text)
                .child(SharedString::from(chip.count.clone())),
        )
        .on_hover(move |hovered, _, _| {
            intents.send(if *hovered {
                enter.clone()
            } else {
                leave.clone()
            })
        })
        .on_click(ctx.intents.on_click_here(chip.toggle.clone()))
        .when_some(chip.tip.as_ref(), |row, tip| {
            row.child(tip_view(key, chip, tip, ctx))
        })
        .into_any_element()
}

/// Infobulle au-dessus de la pastille, peinte après le fil ; la survoler
/// la garde ouverte, pour atteindre « Retirer ».
fn tip_view(key: &str, chip: &ChipView, tip: &TipView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let intents = ctx.intents.clone();
    let (enter, leave) = (tip.enter.clone(), tip.leave.clone());
    let body = raised(t)
        .id(SharedString::from(format!(
            "reactors-{key}-{}",
            chip.emoji.as_str()
        )))
        .occlude()
        .max_w(t.emoji.tip_width)
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .px(t.space.lg)
        .py(t.space.md)
        .rounded(t.radius.lg)
        .font_family(t.font.ui)
        .text_size(t.text.sm)
        .text_color(t.color.text)
        .whitespace_normal()
        .child(SharedString::from(tip.text.clone()))
        .children(tip.remove.as_ref().map(|remove| {
            link(
                SharedString::from(format!("clear-{key}-{}", chip.emoji.as_str())),
                remove.label.clone(),
                ctx.intents.on_click_here(remove.intent.clone()),
                t,
            )
        }))
        .on_hover(move |hovered, _, _| {
            intents.send(if *hovered {
                enter.clone()
            } else {
                leave.clone()
            })
        });
    deferred(
        anchored()
            .anchor(Corner::BottomLeft)
            .snap_to_window()
            .child(body),
    )
    .with_priority(TIP_LAYER)
}

/// « Réagir », parmi les actions visibles au survol du message.
pub(crate) fn react_link(
    id: impl std::fmt::Display,
    view: &ReactionsView,
    ctx: &Painter<'_>,
) -> Option<impl IntoElement> {
    let react = view.react.as_ref()?;
    let intent = react.intent.clone();
    Some(link(
        SharedString::from(format!("react-{id}")),
        react.label.clone(),
        ctx.intents.on_click_here(intent),
        ctx.theme,
    ))
}
