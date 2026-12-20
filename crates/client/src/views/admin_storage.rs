//! "Storage" tab of the admin menu (F255, F256, F259, F267, F271),
//! deletion shown before its confirmation (F256, F258, F272) and storage
//! alert banner (F260, F267). Everything comes ready from the
//! view: labels, figures and actions.

use disvoice_client_core::app::{
    Field, Intent, RemovalView, StorageAlertView, StorageChannelView, StorageFiguresView,
    StorageLimitsView, StorageView, StoredFileView, TotalQuotaView,
};
use disvoice_client_core::i18n::{CommonLabel, StorageLabel};
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::admin_lists::row;
use super::controls::{chip, danger_chip};
use super::modals::{buttons, confirmation, labeled};
use super::widgets::{ButtonKind, LinkGround, button, caption, link_on};
use crate::theme::Theme;

/// "Storage" tab.
pub(crate) fn storage_tab(view: &StorageView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(outcome_row(view, ctx))
        .children(view.figures.as_ref().map(|figures| summary(figures, t)))
        .children(
            view.limits
                .as_ref()
                .map(|limits| limits_form(limits, ctx, cx)),
        )
        .child(older_than(view, ctx, cx))
        .children(view.figures.as_ref().map(|figures| channels(figures, ctx)))
        .children(view.figures.as_ref().map(|figures| largest(figures, ctx)))
}

/// What the last cleanup removed, then "Refresh", which never shrinks:
/// a long result wraps beside it (F272).
fn outcome_row(view: &StorageView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let refresh_label = if view.reading {
        StorageLabel::Reading
    } else {
        StorageLabel::Refresh
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .children(view.outcome.as_ref().map(|text| text_line(text, t))),
        )
        .child(div().flex_shrink_0().child(chip(
            "storage-refresh",
            refresh_label.text(ctx.lang),
            false,
            (!view.reading).then(|| ctx.intents.on_click(view.refresh.clone())),
            t,
        )))
}

fn text_line(text: &str, t: &Theme) -> Div {
    div()
        .text_size(t.text.sm)
        .whitespace_normal()
        .child(SharedString::from(text.to_owned()))
}

/// Database, files, GIF library, disk, quotas.
fn summary(figures: &StorageFiguresView, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .children(figures.lines.iter().map(|line| {
            div()
                .flex()
                .gap(t.space.md)
                .text_size(t.text.sm)
                .child(
                    div()
                        .w(t.size.shortcut_label)
                        .text_color(t.color.faint)
                        .child(SharedString::from(line.label.clone())),
                )
                .child(SharedString::from(line.value.clone()))
        }))
}

/// Maximum size of a file, quotas and alert threshold (F259, F267), once
/// read; a total quota set by the environment is shown without a field
/// (F271).
fn limits_form(view: &StorageLimitsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let field = |label: StorageLabel, field: Field| {
        labeled(label.text(ctx.lang), ctx.input(field, cx), None, t)
    };
    let total = match &view.total_quota {
        TotalQuotaView::Typed(_) => field(StorageLabel::TotalQuota, Field::StorageTotalQuota),
        TotalQuotaView::Locked { value, note } => locked(value, note, ctx),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(caption(StorageLabel::Limits.text(ctx.lang), t).mt(t.space.md))
        .child(field(StorageLabel::MaxFile, Field::StorageMaxFile))
        .child(total)
        .child(field(StorageLabel::MemberQuota, Field::StorageMemberQuota))
        .child(caption(StorageLabel::QuotaHint.text(ctx.lang), t))
        .child(field(
            StorageLabel::AlertPercent,
            Field::StorageAlertPercent,
        ))
        .child(buttons(t).child(button(
            "storage-save",
            StorageLabel::Save.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(view.save.clone())),
            t,
        )))
}

/// Total quota set by the environment of the server: its value and why
/// it cannot be changed here (F271).
fn locked(value: &str, note: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            caption(StorageLabel::TotalQuota.text(ctx.lang).to_uppercase(), t)
                .font_weight(t.weight.semibold),
        )
        .child(
            div()
                .text_size(t.text.sm)
                .child(SharedString::from(value.to_owned())),
        )
        .child(caption(note.to_owned(), t))
}

/// Files older than N days, on the whole server (F256), and direct
/// messages older than N days (F370).
fn older_than(view: &StorageView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let files = (StorageLabel::OlderThan, StorageLabel::Days);
    let direct = (StorageLabel::DirectOlderThan, StorageLabel::DirectDays);
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(StorageLabel::Cleanups.text(ctx.lang), t).mt(t.space.md))
        .child(age_row(
            ("storage-older-than", files, Field::CleanupDays),
            &view.older_than,
            ctx,
            cx,
        ))
        .child(age_row(
            (
                "storage-direct-older-than",
                direct,
                Field::CleanupDirectDays,
            ),
            &view.direct_older_than,
            ctx,
            cx,
        ))
}

/// « {before} [N] {after} [Supprimer] ».
fn age_row(
    (id, (before, after), field): (&'static str, (StorageLabel, StorageLabel), Field),
    action: &Intent,
    ctx: &Ctx,
    cx: &App,
) -> Div {
    let t = ctx.theme;
    row(ctx)
        .flex_wrap()
        .child(caption(before.text(ctx.lang), t))
        .child(div().w(t.size.port_field).child(ctx.input(field, cx)))
        .child(div().flex_1().child(caption(after.text(ctx.lang), t)))
        .child(danger_chip(
            id,
            StorageLabel::Remove.text(ctx.lang),
            ctx.intents.on_click(action.clone()),
            t,
        ))
}

/// Weight of each channel, with its cleanups (F255, F256).
fn channels(figures: &StorageFiguresView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(StorageLabel::Channels.text(ctx.lang), t).mt(t.space.md))
        .children(
            figures
                .channels
                .iter()
                .map(|channel| channel_row(channel, ctx)),
        )
}

fn channel_row(channel: &StorageChannelView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = |what: &str| SharedString::from(format!("storage-{what}-{}", channel.id));
    row(ctx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(format!("#{}", channel.name)))
                .child(caption(channel.detail.clone(), t)),
        )
        .children(channel.remove_files.clone().map(|action| {
            danger_chip(
                id("files"),
                StorageLabel::RemoveFiles.text(ctx.lang),
                ctx.intents.on_click(action),
                t,
            )
        }))
        .children(channel.empty.clone().map(|action| {
            danger_chip(
                id("empty"),
                StorageLabel::Empty.text(ctx.lang),
                ctx.intents.on_click(action),
                t,
            )
        }))
}

/// The largest files (F255).
fn largest(figures: &StorageFiguresView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let empty = figures
        .largest
        .is_empty()
        .then(|| caption(StorageLabel::NoFile.text(ctx.lang), t));
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(StorageLabel::Largest.text(ctx.lang), t).mt(t.space.md))
        .children(empty)
        .children(figures.largest.iter().map(|file| file_row(file, ctx)))
}

fn file_row(file: &StoredFileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    row(ctx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .child(SharedString::from(file.name.clone())),
                )
                .child(caption(file.detail.clone(), t)),
        )
        .child(caption(file.size.clone(), t))
        .child(danger_chip(
            SharedString::from(format!("storage-file-{}", file.id)),
            StorageLabel::Remove.text(ctx.lang),
            ctx.intents.on_click(file.remove.clone()),
            t,
        ))
}

/// What a deletion removes, then "Confirm" once it is known; the buttons
/// go under a text too long to leave them room (F272).
pub(crate) fn removal(view: &RemovalView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    confirmation(
        &view.text,
        div()
            .children(view.cancel.then(|| {
                chip(
                    "cancel-removal",
                    CommonLabel::Cancel.text(ctx.lang),
                    false,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                )
            }))
            .children(view.confirm.clone().map(|action| {
                danger_chip(
                    "confirm-removal",
                    CommonLabel::Confirm.text(ctx.lang),
                    ctx.intents.on_click(action),
                    t,
                )
            })),
        t,
    )
}

/// "The server storage is almost full." with its link to the tab (F260)
/// and "Close" (F267).
pub(crate) fn alert_banner(alert: &StorageAlertView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.sm)
        .rounded(t.radius.xl)
        .bg(t.color.danger)
        .text_size(t.text.md)
        .font_weight(t.weight.medium)
        .text_color(t.color.on_danger)
        .child(SharedString::from(alert.text.clone()))
        .child(link_on(
            "storage-alert-link",
            alert.link.clone(),
            ctx.intents.on_click(alert.action.clone()),
            LinkGround::Danger,
            t,
        ))
        .child(div().flex_1())
        .child(link_on(
            "storage-alert-close",
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(alert.close.clone()),
            LinkGround::Danger,
            t,
        ))
}
