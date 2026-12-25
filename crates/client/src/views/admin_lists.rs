//! "Canaux" tab (F13, F26, F57, F73) of the administration menu, and the
//! list rows it shares with the "Membres" tab
//! ([`super::admin_members`]).

use disvoice_client_core::app::{
    AdminCategoryView, AdminChannelView, AdminIntent, AdminTarget, AdminView, ChannelKindView,
    ChannelSettingView, Field, Intent, Step,
};
use disvoice_client_core::i18n::{AdminLabel, CommonLabel};
use gpui::{
    AnyElement, App, Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::select::select;
use super::widgets::caption;

/// Click that passes along an administration action.
pub(super) fn admin(
    ctx: &Ctx,
    action: AdminIntent,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    ctx.intents.on_click(Intent::Admin(action))
}

/// Button only active if the action is possible.
pub(super) fn step_chip(
    id: String,
    label: &'static str,
    enabled: bool,
    action: AdminIntent,
    ctx: &Ctx,
) -> impl gpui::IntoElement {
    chip(
        SharedString::from(id),
        label,
        false,
        enabled.then(|| admin(ctx, action)),
        ctx.theme,
    )
}

/// List row, separated from the next by a rule.
pub(super) fn row(ctx: &Ctx) -> Div {
    separated(line(ctx), ctx)
}

/// List item, separated from the next by a rule.
fn separated(element: Div, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    element
        .py(t.space.xs)
        .border_b(t.size.border)
        .border_color(t.color.divider)
}

fn line(ctx: &Ctx) -> Div {
    div().flex().items_center().gap(ctx.theme.space.md)
}

/// Name, or rename field in its place.
fn name_or_rename(name: &str, renaming: bool, ctx: &Ctx, cx: &App) -> AnyElement {
    if renaming {
        div()
            .flex_1()
            .child(ctx.input(Field::Rename, cx))
            .into_any_element()
    } else {
        // Never squeezed under half the least width of a name: it keeps
        // room before the category beside it (F272).
        div()
            .flex_1()
            .min_w(ctx.theme.size.admin_text_min / 2.)
            .truncate()
            .child(SharedString::from(name.to_owned()))
            .into_any_element()
    }
}

/// Categories and channels.
pub(crate) fn channels_tab(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(caption(AdminLabel::Categories.text(ctx.lang), t))
        .child(
            row(ctx)
                .child(div().flex_1().child(ctx.input(Field::NewCategory, cx)))
                .child(chip(
                    "create-category",
                    CommonLabel::Create.text(ctx.lang),
                    true,
                    Some(admin(ctx, AdminIntent::CreateCategory)),
                    t,
                )),
        )
        .children(
            view.categories
                .iter()
                .map(|category| category_row(category, ctx, cx)),
        )
        .child(caption(AdminLabel::Channels.text(ctx.lang), t).mt(t.space.md))
        .child(new_channel(view, ctx, cx))
        .children(view.channels.iter().map(|channel| {
            let editor = view
                .retention
                .as_ref()
                .filter(|editor| editor.channel == channel.id)
                .map(|editor| super::admin_retention::retention_editor(editor, ctx));
            channel_row(channel, ctx, cx).children(editor)
        }))
}

fn category_row(category: &AdminCategoryView, ctx: &Ctx, cx: &App) -> Div {
    let target = AdminTarget::Category(category.id);
    let id = |what: &str| format!("category-{what}-{}", category.id);
    row(ctx)
        .child(name_or_rename(&category.name, category.renaming, ctx, cx))
        .child(step_chip(
            id("up"),
            "↑",
            category.can_up,
            AdminIntent::Move(target, Step::Down),
            ctx,
        ))
        .child(step_chip(
            id("down"),
            "↓",
            category.can_down,
            AdminIntent::Move(target, Step::Up),
            ctx,
        ))
        .child(rename_chip(id("rename"), category.renaming, target, ctx))
        .child(danger_chip(
            SharedString::from(id("delete")),
            CommonLabel::Delete.text(ctx.lang),
            admin(ctx, AdminIntent::Delete(target)),
            ctx.theme,
        ))
}

fn rename_chip(
    id: String,
    renaming: bool,
    target: AdminTarget,
    ctx: &Ctx,
) -> impl gpui::IntoElement {
    let (label, action) = if renaming {
        (CommonLabel::Validate, AdminIntent::ConfirmRename)
    } else {
        (CommonLabel::Rename, AdminIntent::StartRename(target))
    };
    chip(
        SharedString::from(id),
        label.text(ctx.lang),
        renaming,
        Some(admin(ctx, action)),
        ctx.theme,
    )
}

fn new_channel(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let kind = |id: &'static str, label: AdminLabel, kind: ChannelKindView| {
        chip(
            id,
            label.text(ctx.lang),
            view.new_kind == kind,
            Some(admin(ctx, AdminIntent::SetNewChannelKind(kind))),
            t,
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            row(ctx)
                .child(div().flex_1().child(ctx.input(Field::NewChannel, cx)))
                .child(kind(
                    "kind-text",
                    AdminLabel::TextKind,
                    ChannelKindView::Text,
                ))
                .child(kind(
                    "kind-voice",
                    AdminLabel::VoiceKind,
                    ChannelKindView::Voice,
                ))
                .child(chip(
                    "create-channel",
                    CommonLabel::Create.text(ctx.lang),
                    true,
                    Some(admin(ctx, AdminIntent::CreateChannel)),
                    t,
                )),
        )
        .child(parents(view, ctx))
}

/// Category of the new channel, as chosen.
fn parents(view: &AdminView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let parents = view.parents.iter().enumerate().map(|(index, parent)| {
        chip(
            SharedString::from(format!("parent-{index}")),
            parent.name.clone(),
            parent.selected,
            Some(admin(ctx, AdminIntent::SetNewChannelCategory(parent.id))),
            t,
        )
    });
    div()
        .flex()
        .flex_wrap()
        .gap(t.space.xs)
        .child(caption(AdminLabel::ParentCategory.text(ctx.lang), t))
        .children(parents)
}

/// Bitrate of a voice channel, by step (F26).
fn bitrate(channel: &AdminChannelView, ctx: &Ctx) -> Option<Div> {
    let id = |what: &str| format!("channel-{what}-{}", channel.id);
    let text = channel.bitrate.as_ref()?;
    Some(
        div()
            .flex()
            .items_center()
            .gap(ctx.theme.space.xs)
            .child(step_chip(
                id("slower"),
                "−",
                channel.can_slower,
                AdminIntent::StepBitrate(channel.id, Step::Down),
                ctx,
            ))
            .child(caption(text.clone(), ctx.theme))
            .child(step_chip(
                id("faster"),
                "+",
                channel.can_faster,
                AdminIntent::StepBitrate(channel.id, Step::Up),
                ctx,
            )),
    )
}

/// Channel: its actions, then its settings on a second row.
fn channel_row(channel: &AdminChannelView, ctx: &Ctx, cx: &App) -> Div {
    separated(div().flex().flex_col().gap(ctx.theme.space.xs), ctx)
        .child(channel_actions(channel, ctx, cx))
        .child(channel_settings(channel, ctx))
}

/// History (F57), access (F73), formatting (F199), files (F236), for a voice
/// channel the right to share the screen (F119), changed with a click;
/// retention (F258, F270), which opens its choice; and, for a voice channel,
/// the right to turn on one's webcam (F469), in a dropdown. The settings wrap
/// onto as many lines as needed: all stay visible (F272).
fn channel_settings(channel: &AdminChannelView, ctx: &Ctx) -> Div {
    let setting = |what: &str, setting: &ChannelSettingView| {
        chip(
            SharedString::from(format!("channel-{what}-{}", channel.id)),
            setting.label.clone(),
            setting.highlighted,
            Some(admin(ctx, setting.action.clone())),
            ctx.theme,
        )
    };
    line(ctx)
        .flex_wrap()
        .items_end()
        .pl(ctx.theme.size.admin_indent)
        .child(setting("history", &channel.history))
        .child(setting("audience", &channel.audience))
        .child(setting("formatting", &channel.formatting))
        .child(setting("files", &channel.files))
        .children(channel.share.as_ref().map(|share| setting("share", share)))
        .child(super::admin_retention::retention_chip(
            channel.id,
            &channel.retention,
            ctx,
        ))
        .children(channel.webcam.as_ref().map(|view| select(view, ctx)))
}

/// Name and category, then the actions: beside them while the name keeps
/// its least width, under them otherwise; a long name or category ends
/// with an ellipsis, the name keeping room before the category (F272).
fn channel_actions(channel: &AdminChannelView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let icon = super::widgets::channel_sign(channel.kind);
    line(ctx)
        .flex_wrap()
        .child(
            line(ctx)
                .flex_1()
                .min_w(t.size.admin_text_min)
                .child(
                    div()
                        .flex_none()
                        .w(t.size.channel_mark)
                        .text_color(t.color.faint)
                        .child(icon),
                )
                .child(name_or_rename(&channel.name, channel.renaming, ctx, cx))
                .child(
                    caption(channel.category.clone(), t)
                        .max_w(t.size.admin_text_min / 2.)
                        .truncate(),
                ),
        )
        .child(channel_buttons(channel, ctx))
}

/// Bitrate, moves, rename and delete of a channel, kept together.
fn channel_buttons(channel: &AdminChannelView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let target = AdminTarget::Channel(channel.id);
    let id = |what: &str| format!("channel-{what}-{}", channel.id);
    line(ctx)
        .flex_wrap()
        .justify_end()
        .ml_auto()
        .children(bitrate(channel, ctx))
        .child(step_chip(
            id("up"),
            "↑",
            channel.can_up,
            AdminIntent::Move(target, Step::Down),
            ctx,
        ))
        .child(step_chip(
            id("down"),
            "↓",
            channel.can_down,
            AdminIntent::Move(target, Step::Up),
            ctx,
        ))
        .child(chip(
            SharedString::from(id("move")),
            AdminLabel::NextCategory.text(ctx.lang),
            false,
            Some(admin(ctx, AdminIntent::MoveToNextCategory(channel.id))),
            t,
        ))
        .child(rename_chip(id("rename"), channel.renaming, target, ctx))
        .child(danger_chip(
            SharedString::from(id("delete")),
            CommonLabel::Delete.text(ctx.lang),
            admin(ctx, AdminIntent::Delete(target)),
            t,
        ))
}
