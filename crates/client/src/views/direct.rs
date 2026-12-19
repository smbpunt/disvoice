//! "Direct messages" section under the channels (F323): a row per
//! conversation with the other's picture or initials, their nickname, an
//! excerpt of the last message and the unread badge in the colour of the
//! mentions (F324), "Hide" (F325), "See more" and the empty state. Nothing
//! is decided here.

use disvoice_client_core::app::{DirectRowView, DirectSectionView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::pins::excerpt;
use super::widgets::{AvatarSize, Face, avatar, caption, direct_pill, link, section_label};
use crate::tooltip::Tooltip;

/// The section, after the channel groups.
pub(crate) fn section(direct: &DirectSectionView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .mb(t.space.xl)
        .child(
            section_label(&direct.title, t)
                .px(t.space.lg)
                .py(t.space.sm),
        )
        .children(
            direct
                .empty
                .clone()
                .map(|empty| caption(empty, t).px(t.space.lg).py(t.space.sm)),
        )
        .children(direct.rows.iter().map(|row| row_view(row, ctx)))
        .children(direct.more.as_ref().map(|(label, intent)| {
            div().px(t.space.lg).py(t.space.sm).child(link(
                "direct-more",
                label.clone(),
                ctx.intents.on_click_here(intent.clone()),
                t,
            ))
        }))
}

/// A conversation: avatar, nickname over the excerpt, badge, "Hide".
fn row_view(row: &DirectRowView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let face = Face::new(&row.monogram, row.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    div()
        .id(SharedString::from(format!("direct-{}", row.channel)))
        .flex()
        .items_center()
        .gap(t.space.lg)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .when(row.selected, |line| line.bg(t.color.selected))
        .child(avatar(face, size, ctx.pictures, t))
        .child(row_text(row, ctx))
        .children(row.unread.as_deref().map(|count| direct_pill(count, t)))
        .child(hide_button(row, ctx))
        .on_click(ctx.intents.on_click(row.action.clone()))
}

/// Name of the other, bright while unread or selected, and the excerpt of
/// the last message.
fn row_text(row: &DirectRowView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let strong = row.selected || row.unread.is_some();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(t.text.lg)
                .text_color(if strong { t.color.text } else { t.color.muted })
                .child(SharedString::from(row.name.clone())),
        )
        .when(!row.excerpt.is_empty(), |text| {
            text.child(
                div()
                    .truncate()
                    .text_size(t.text.caption)
                    .child(excerpt(&row.excerpt, t)),
            )
        })
}

/// "×" that hides the conversation.
fn hide_button(row: &DirectRowView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let (label, hide) = &row.hide;
    div()
        .id(SharedString::from(format!("direct-hide-{}", row.channel)))
        .flex_none()
        .px(t.space.xs)
        .text_color(t.color.faint)
        .child("\u{00d7}")
        .tooltip(Tooltip::text(label.clone()))
        .on_click(ctx.intents.on_click_here(hide.clone()))
}
