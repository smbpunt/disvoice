//! Retention of a channel in the "Channels" tab of the admin menu (F258,
//! F270): its button, and the choice of the files and messages kept.

use disvoice_client_core::app::{Intent, RetentionEditView, RetentionOptionView};
use disvoice_client_core::i18n::{CommonLabel, StorageLabel};
use gpui::{Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::chip;
use super::widgets::caption;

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
        .child(caption(view.hint.clone(), t).whitespace_normal())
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
