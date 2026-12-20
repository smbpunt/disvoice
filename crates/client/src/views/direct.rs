//! "Direct messages" section under the channels (F323): its "+" (F321),
//! a row per conversation with the other's picture or initials (two for
//! a group, F318), its name, an excerpt of the last message and the
//! unread badge in the colour of the mentions (F324), the crossed bell of
//! a conversation set to « Rien » and its « Notifications » menu on a
//! right click (F342, F343), "Hide" (F325), "See more" and the empty
//! state. Nothing is decided here.

use disvoice_client_core::app::{DirectRowView, DirectSectionView, Intent};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::pins::excerpt;
use super::widgets::{AvatarSize, Face, avatar, caption, direct_pill, link, section_label};
use super::{Ctx, notifications};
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
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(t.space.lg)
                .py(t.space.sm)
                .child(section_label(&direct.title, t))
                .children(direct.new.as_ref().map(|new| new_button(new, ctx))),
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
        .child(faces(row, ctx))
        .child(row_text(row, ctx))
        .when(row.muted, |line| line.child(notifications::muted_mark(ctx)))
        .children(row.unread.as_deref().map(|count| direct_pill(count, t)))
        .child(hide_button(row, ctx))
        .on_click(ctx.intents.on_click(row.action.clone()))
        .on_mouse_down(
            MouseButton::Right,
            ctx.intents.on_right_click(row.level_menu.clone()),
        )
}

/// The other's avatar; a group's two first others, the second over the
/// corner of the first (F318).
fn faces(row: &DirectRowView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let face = Face::new(&row.monogram, row.photo.as_ref());
    let Some((monogram, photo)) = &row.second else {
        let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
        return div().flex_none().child(avatar(face, size, ctx.pictures, t));
    };
    let small = AvatarSize::new(t.size.avatar_md * 0.7, t.text.xs);
    let second = Face::new(monogram, photo.as_ref());
    div()
        .flex_none()
        .relative()
        .size(t.size.avatar_md)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(avatar(face, small, ctx.pictures, t)),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .right_0()
                .child(avatar(second, small, ctx.pictures, t)),
        )
}

/// "+": the member picker (F321).
fn new_button((label, intent): &(String, Intent), ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id("direct-new")
        .px(t.space.xs)
        .text_color(t.color.muted)
        .cursor_pointer()
        .child("+")
        .tooltip(Tooltip::text(label.clone()))
        .on_click(ctx.intents.on_click_here(intent.clone()))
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
