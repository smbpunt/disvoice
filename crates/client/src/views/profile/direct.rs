//! My direct messages in the "Profile" tab (F335, F339): « Refuser les
//! messages privés » with the sentence on encryption, then « Membres
//! bloqués », each with « Débloquer ». The model decides; this draws.

use disvoice_client_core::app::{BlockedRowView, BlockedView, DirectPartView, RefuseView};
use disvoice_client_core::i18n::ProfileLabel;
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::super::Ctx;
use super::super::controls::{toggle, toggle_disabled};
use super::super::widgets::{AvatarSize, ButtonKind, Face, avatar, button, caption, error_text};
use super::{group, part_state};

/// The part, under the profile.
pub(super) fn render(view: &DirectPartView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .child(refuse(&view.refuse, ctx))
        .child(blocked(&view.blocked_title, &view.blocked, ctx))
}

/// The box, greyed while saving or disconnected, and the sentence on
/// encryption beside it (F331, F339).
fn refuse(view: &RefuseView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = "profile-refuse-direct";
    let setting = match &view.toggle {
        Some(intent) => div().child(toggle(id, &view.label, view.on, intent.clone(), ctx)),
        None => div().child(toggle_disabled(id, &view.label, view.on, t)),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(setting)
        .child(caption(view.notice.clone(), t).whitespace_normal())
        .children(part_state(&view.state, ctx))
}

/// « Membres bloqués », as read.
fn blocked(title: &str, view: &BlockedView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let group = group(title, ctx);
    match view {
        BlockedView::Loading => group.child(caption(ProfileLabel::Loading.text(ctx.lang), t)),
        BlockedView::Failed(why) => group.children(error_text(Some(why), t)),
        BlockedView::Read { rows, empty } => group
            .children(empty.as_ref().map(|empty| caption(empty.clone(), t)))
            .children(rows.iter().map(|row| blocked_row(row, ctx))),
    }
}

/// A blocked member: avatar, nickname, « Débloquer ».
fn blocked_row(row: &BlockedRowView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&row.monogram, row.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    let unblock = ctx.intents.on_click(row.unblock.intent.clone());
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(avatar(face, size, ctx.pictures, t))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(row.name.clone())),
        )
        .child(button(
            SharedString::from(format!("profile-unblock-{}", row.user)),
            row.unblock.label.clone(),
            ButtonKind::Secondary,
            Some(unblock),
            t,
        ))
}
