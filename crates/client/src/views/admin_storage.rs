//! "Storage" tab of the admin menu (F255, F256, F259), deletion shown
//! before its confirmation (F256, F258), retention choice of a channel
//! (F258) and storage alert banner (F260). Everything comes ready from the
//! view: labels, figures and actions.

use disvoice_client_core::app::{
    Field, Intent, RemovalView, RetentionEditView, RetentionOptionView, StorageAlertView,
    StorageChannelView, StorageFiguresView, StorageLimitsView, StorageView, StoredFileView,
};
use disvoice_client_core::i18n::{CommonLabel, StorageLabel};
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::admin_lists::row;
use super::controls::{chip, danger_chip};
use super::modals::{buttons, labeled};
use super::widgets::{ButtonKind, LinkGround, button, caption, link_on};
use crate::theme::Theme;

/// "Storage" tab.
pub(crate) fn storage_tab(view: &StorageView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let refresh_label = if view.reading {
        StorageLabel::Reading
    } else {
        StorageLabel::Refresh
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t.space.md)
                .children(view.outcome.as_ref().map(|text| text_line(text, t)))
                .child(div().flex_1())
                .child(chip(
                    "storage-refresh",
                    refresh_label.text(ctx.lang),
                    false,
                    (!view.reading).then(|| ctx.intents.on_click(view.refresh.clone())),
                    t,
                )),
        )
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

/// Maximum size of a file and quotas (F259), once read.
fn limits_form(view: &StorageLimitsView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let field = |label: StorageLabel, field: Field| {
        labeled(label.text(ctx.lang), ctx.input(field, cx), None, t)
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(caption(StorageLabel::Limits.text(ctx.lang), t).mt(t.space.md))
        .child(field(StorageLabel::MaxFile, Field::StorageMaxFile))
        .child(field(StorageLabel::TotalQuota, Field::StorageTotalQuota))
        .child(field(StorageLabel::MemberQuota, Field::StorageMemberQuota))
        .child(caption(StorageLabel::QuotaHint.text(ctx.lang), t))
        .child(buttons(t).child(button(
            "storage-save",
            StorageLabel::Save.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(view.save.clone())),
            t,
        )))
}

/// Files older than N days, on the whole server (F256).
fn older_than(view: &StorageView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(caption(StorageLabel::Cleanups.text(ctx.lang), t).mt(t.space.md))
        .child(
            row(ctx)
                .child(caption(StorageLabel::OlderThan.text(ctx.lang), t))
                .child(
                    div()
                        .w(t.size.port_field)
                        .child(ctx.input(Field::CleanupDays, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .child(caption(StorageLabel::Days.text(ctx.lang), t)),
                )
                .child(danger_chip(
                    "storage-older-than",
                    StorageLabel::Remove.text(ctx.lang),
                    ctx.intents.on_click(view.older_than.clone()),
                    t,
                )),
        )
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

/// What a deletion removes, then "Confirm" once it is known.
pub(crate) fn removal(view: &RemovalView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(text_line(&view.text, t).flex_1())
        .child(
            div()
                .flex()
                .gap(t.space.xs)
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
        )
}

/// Retention button of a channel (F258).
pub(crate) fn retention_chip(
    channel: impl std::fmt::Display,
    view: &RetentionOptionView,
    ctx: &Ctx,
) -> impl gpui::IntoElement {
    chip(
        SharedString::from(format!("channel-retention-{channel}")),
        view.label.clone(),
        view.selected,
        Some(ctx.intents.on_click(view.action.clone())),
        ctx.theme,
    )
}

/// Files and messages kept by a channel, chosen then applied (F258).
pub(crate) fn retention_editor(view: &RetentionEditView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .pl(t.size.admin_indent)
        .child(retention_options(
            "files",
            StorageLabel::KeepFiles,
            &view.files,
            ctx,
        ))
        .child(retention_options(
            "messages",
            StorageLabel::KeepMessages,
            &view.messages,
            ctx,
        ))
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .child(chip(
                    "retention-cancel",
                    CommonLabel::Cancel.text(ctx.lang),
                    false,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                    t,
                ))
                .child(chip(
                    "retention-apply",
                    StorageLabel::Apply.text(ctx.lang),
                    true,
                    Some(ctx.intents.on_click(view.apply.clone())),
                    t,
                )),
        )
}

/// "Files kept" or "Messages kept", then the durations to choose from.
fn retention_options(
    what: &str,
    label: StorageLabel,
    options: &[RetentionOptionView],
    ctx: &Ctx,
) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.xs)
        .child(caption(label.text(ctx.lang), t))
        .children(options.iter().enumerate().map(|(index, option)| {
            chip(
                SharedString::from(format!("retention-{what}-{index}")),
                option.label.clone(),
                option.selected,
                Some(ctx.intents.on_click(option.action.clone())),
                t,
            )
        }))
}

/// "The server storage is almost full." with its link to the tab (F260).
pub(crate) fn alert_banner(alert: &StorageAlertView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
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
}
