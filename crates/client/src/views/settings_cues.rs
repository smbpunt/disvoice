//! List of the interface sounds of the "Audio et micro" tab (F357 to
//! F359), under "Sons d'interface" and its volume: each category with its
//! switch, then its sounds, each with its switch and "Écouter". The sounds
//! of a category switched off are dimmed, their switches kept.

use disvoice_client_core::app::{CueCategoryView, CueRowView};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::toggle;
use super::widgets::{ButtonKind, button};

/// The categories and their sounds.
pub(crate) fn render(sounds: &[CueCategoryView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .children(sounds.iter().map(|category| category_block(category, ctx)))
}

/// A category: its switch, then its sounds, set back under it.
fn category_block(category: &CueCategoryView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(div().font_weight(t.weight.semibold).child(toggle(
            SharedString::from(format!("cue-category-{:?}", category.category)),
            &category.title,
            category.on,
            category.toggle.clone(),
            ctx,
        )))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.sm)
                .pl(t.space.x2l)
                .children(category.cues.iter().map(|row| cue_row(row, ctx))),
        )
}

/// A sound: its switch, dimmed when its category is off, and "Écouter".
fn cue_row(row: &CueRowView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let switch = div().flex_1().min_w_0().child(toggle(
        SharedString::from(format!("cue-{:?}", row.kind)),
        &row.label,
        row.on,
        row.toggle.clone(),
        ctx,
    ));
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(if row.dimmed {
            switch.opacity(t.opacity.disabled)
        } else {
            switch
        })
        .child(button(
            SharedString::from(format!("cue-listen-{:?}", row.kind)),
            row.listen_label.clone(),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(row.listen.clone())),
            t,
        ))
}
