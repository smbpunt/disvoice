//! Groups on screen (F318 to F321, F327, F328, F331, F379, F380): the member
//! picker, the window of a group's name, "Leave this group?", "Remove
//! {pseudo} from the group?", what the header of a group offers, the
//! discreet lines and "Seen" in the thread, and "typing…" under it. Nothing
//! is decided here.

use disvoice_client_core::app::{
    Field, GroupActionsView, GroupNameView, Intent, LeaveGroupView, MemberPickerView, MessageView,
    PickRowView, RemoveParticipantView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::message::Painter;
use super::modals::{buttons, card, paragraph};
use super::widgets::{AvatarSize, ButtonKind, Face, avatar, button, caption, error_text, link};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// The member picker: the sentence on encryption, the search, the
/// members with their tick, the refusal of a tenth (F318, F321, F331).
pub(crate) fn picker(view: &MemberPickerView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    card(&view.title, t)
        .children(view.notice.clone().map(|notice| paragraph(notice, t)))
        .child(ctx.input(Field::MemberQuery, cx))
        .child(
            div()
                .id("member-picker-rows")
                .flex()
                .flex_col()
                .max_h(t.size.dialog)
                .overflow_y_scroll()
                .children(view.rows.iter().map(|row| pick_row(row, ctx)))
                .children(
                    view.empty
                        .clone()
                        .map(|empty| caption(empty, t).py(t.space.sm)),
                ),
        )
        .children(error_text(view.error.as_ref(), t))
        .child(
            buttons(t)
                .child(action(
                    "picker-cancel",
                    &view.cancel,
                    ButtonKind::Secondary,
                    ctx,
                ))
                .child(match &view.confirm {
                    Some(confirm) => action("picker-confirm", confirm, ButtonKind::Primary, ctx),
                    None => button(
                        "picker-confirm",
                        "",
                        ButtonKind::Primary,
                        None::<fn(&gpui::ClickEvent, &mut gpui::Window, &mut App)>,
                        t,
                    )
                    .invisible(),
                }),
        )
}

/// A member of the picker: avatar, nickname, tick; greyed with its
/// reason when they cannot be written to (F332, F339).
fn pick_row(row: &PickRowView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let face = Face::new(&row.monogram, row.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.caption);
    let line = div()
        .id(SharedString::from(format!("pick-{}", row.user)))
        .flex()
        .items_center()
        .gap(t.space.lg)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .when(row.ticked, |line| line.bg(t.color.selected))
        .child(avatar(face, size, ctx.pictures, t))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .truncate()
                        .text_size(t.text.md)
                        .child(SharedString::from(row.name.clone())),
                )
                .children(row.why.as_ref().map(|why| {
                    div()
                        .text_size(t.text.caption)
                        .text_color(t.color.muted)
                        .child(SharedString::from(why.clone()))
                })),
        )
        .child(
            div()
                .text_color(t.color.accent)
                .child(if row.ticked { "\u{2713}" } else { "" }),
        );
    match &row.action {
        Some(action) => line
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(ctx.intents.on_click_here(action.clone())),
        None => line.opacity(t.opacity.disabled),
    }
}

/// The window of a group's name (F318).
pub(crate) fn name(view: &GroupNameView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    card(&view.title, t)
        .child(ctx.input(Field::GroupName, cx))
        .children(error_text(view.error.as_ref(), t))
        .child(
            buttons(t)
                .child(action(
                    "name-cancel",
                    &view.cancel,
                    ButtonKind::Secondary,
                    ctx,
                ))
                .child(action(
                    "name-confirm",
                    &view.confirm,
                    ButtonKind::Primary,
                    ctx,
                )),
        )
}

/// "Leave this group?": « Annuler » sends nothing (F319).
pub(crate) fn leave(view: &LeaveGroupView, ctx: &Ctx) -> Div {
    question(
        &view.question,
        (&view.cancel, &view.confirm),
        ("leave-cancel", "leave-confirm"),
        ctx,
    )
}

/// "Remove {nickname} from the group?": « Annuler » sends nothing (F380).
pub(crate) fn remove_participant(view: &RemoveParticipantView, ctx: &Ctx) -> Div {
    question(
        &view.question,
        (&view.cancel, &view.confirm),
        ("remove-cancel", "remove-confirm"),
        ctx,
    )
}

/// A question with its two buttons, the second one dangerous.
fn question(
    text: &str,
    (cancel, confirm): (&(String, Intent), &(String, Intent)),
    (cancel_id, confirm_id): (&'static str, &'static str),
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    card(text, t).child(
        buttons(t)
            .child(action(cancel_id, cancel, ButtonKind::Secondary, ctx))
            .child(action(confirm_id, confirm, ButtonKind::Danger, ctx)),
    )
}

fn action(
    id: &'static str,
    (label, intent): &(String, Intent),
    kind: ButtonKind,
    ctx: &Ctx,
) -> gpui::Stateful<Div> {
    button(
        id,
        label.clone(),
        kind,
        Some(ctx.intents.on_click(intent.clone())),
        ctx.theme,
    )
}

/// « Ajouter » and « Quitter le groupe », in the header of a group,
/// beside the pinned button (F379).
pub(crate) fn header_actions(group: &GroupActionsView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let links = [
        group.add.as_ref().map(|add| ("group-add", add)),
        Some(("group-leave", &group.leave)),
    ];
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.lg)
        .children(links.into_iter().flatten().map(|(id, (label, intent))| {
            link(
                id,
                label.clone(),
                ctx.intents.on_click_here(intent.clone()),
                t,
            )
        }))
}

/// The pencil at the right of a group's name, for its manager: opens the
/// window of the name (F379).
pub(crate) fn rename_pencil((label, intent): &(String, Intent), ctx: &Ctx) -> gpui::Stateful<Div> {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id("group-rename")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(t.space.xs)
        .rounded(t.radius.sm)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            svg()
                .path(icons::PENCIL)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .tooltip(Tooltip::text(label.clone()))
        .on_click(ctx.intents.on_click_here(intent.clone()))
}

/// A message of the thread with what a conversation adds under it: "Seen"
/// (F328) and the discreet lines of a group (F320).
pub(crate) fn with_marks(
    row: AnyElement,
    message: &MessageView,
    painter: &Painter<'_>,
) -> AnyElement {
    if message.seen.is_none() && message.notices.is_empty() {
        return row;
    }
    let t = painter.theme;
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(row)
        .children(
            message
                .seen
                .clone()
                .map(|seen| discreet(seen, t).flex().justify_end()),
        )
        .children(message.notices.iter().map(|line| discreet(line.clone(), t)))
        .into_any_element()
}

/// Discreet lines before the loaded messages (F320).
pub(crate) fn lead(lines: &[String], t: &Theme) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .children(lines.iter().map(|line| discreet(line.clone(), t)))
}

/// "{pseudo} écrit…" under the thread (F327); an empty line keeps its
/// height, so the thread does not jump.
pub(crate) fn typing(text: Option<&String>, t: &Theme) -> impl IntoElement {
    discreet(text.cloned().unwrap_or_default(), t)
        .h(t.text.xs * 2.)
        .px(t.space.x2l)
}

/// A small muted line.
fn discreet(text: String, t: &Theme) -> Div {
    div()
        .px(t.space.md)
        .py(t.space.xs)
        .font_family(t.font.ui)
        .text_size(t.text.xs)
        .text_color(t.color.muted)
        .child(SharedString::from(text))
}
