//! Onglets « Canaux » (F13, F26, F57, F73) et « Membres » (F41) du menu
//! d'administration.

use disvoice_client_core::app::{
    AdminCategoryView, AdminChannelView, AdminIntent, AdminMemberView, AdminTarget, AdminView,
    BanView, ChannelKindView, ChannelSettingView, Field, Intent, Step,
};
use disvoice_client_core::i18n::{AdminLabel, AdminText, CommonLabel};
use gpui::{
    AnyElement, App, Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, rgb,
};

use super::Ctx;
use super::controls::{chip, danger_chip};
use super::widgets::{caption, error_text};
use crate::theme;

fn admin(
    ctx: &Ctx,
    action: AdminIntent,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut App) + 'static {
    ctx.intents.on_click(Intent::Admin(action))
}

/// Bouton seulement actif si l'action est possible.
fn step_chip(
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
    )
}

fn row() -> Div {
    separated(line())
}

/// Élément de liste, séparé du suivant par un filet.
fn separated(element: Div) -> Div {
    element
        .py_1()
        .border_b_1()
        .border_color(rgb(theme::INPUT_BG))
}

fn line() -> Div {
    div().flex().items_center().gap_2()
}

/// Nom, ou champ de renommage à sa place.
fn name_or_rename(name: &str, renaming: bool, ctx: &Ctx, cx: &App) -> AnyElement {
    if renaming {
        div()
            .flex_1()
            .child(ctx.input(Field::Rename, cx))
            .into_any_element()
    } else {
        div()
            .flex_1()
            .truncate()
            .child(SharedString::from(name.to_owned()))
            .into_any_element()
    }
}

/// Catégories et canaux.
pub(crate) fn channels_tab(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(caption(AdminLabel::Categories.text(ctx.lang)))
        .child(
            row()
                .child(div().flex_1().child(ctx.input(Field::NewCategory, cx)))
                .child(chip(
                    "create-category",
                    CommonLabel::Create.text(ctx.lang),
                    true,
                    Some(admin(ctx, AdminIntent::CreateCategory)),
                )),
        )
        .children(
            view.categories
                .iter()
                .map(|category| category_row(category, ctx, cx)),
        )
        .child(caption(AdminLabel::Channels.text(ctx.lang)).mt_2())
        .child(new_channel(view, ctx, cx))
        .children(
            view.channels
                .iter()
                .map(|channel| channel_row(channel, ctx, cx)),
        )
}

fn category_row(category: &AdminCategoryView, ctx: &Ctx, cx: &App) -> Div {
    let target = AdminTarget::Category(category.id);
    let id = |what: &str| format!("category-{what}-{}", category.id);
    row()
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
    )
}

fn new_channel(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let kind = |id: &'static str, label: AdminLabel, kind: ChannelKindView| {
        chip(
            id,
            label.text(ctx.lang),
            view.new_kind == kind,
            Some(admin(ctx, AdminIntent::SetNewChannelKind(kind))),
        )
    };
    let parents = view.parents.iter().enumerate().map(|(index, parent)| {
        chip(
            SharedString::from(format!("parent-{index}")),
            parent.name.clone(),
            parent.selected,
            Some(admin(ctx, AdminIntent::SetNewChannelCategory(parent.id))),
        )
    });
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            row()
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
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .child(caption(AdminLabel::ParentCategory.text(ctx.lang)))
                .children(parents),
        )
}

/// Débit d'un canal vocal, par pas (F26).
fn bitrate(channel: &AdminChannelView, ctx: &Ctx) -> Option<Div> {
    let id = |what: &str| format!("channel-{what}-{}", channel.id);
    let text = channel.bitrate.as_ref()?;
    Some(
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(step_chip(
                id("slower"),
                "−",
                channel.can_slower,
                AdminIntent::StepBitrate(channel.id, Step::Down),
                ctx,
            ))
            .child(caption(text.clone()))
            .child(step_chip(
                id("faster"),
                "+",
                channel.can_faster,
                AdminIntent::StepBitrate(channel.id, Step::Up),
                ctx,
            )),
    )
}

/// Canal : ses actions, puis ses réglages sur une seconde ligne.
fn channel_row(channel: &AdminChannelView, ctx: &Ctx, cx: &App) -> Div {
    separated(div().flex().flex_col().gap_1())
        .child(channel_actions(channel, ctx, cx))
        .child(channel_settings(channel, ctx))
}

/// Historique (F57), accès (F73) et, pour un canal vocal, droit de
/// partager l'écran (F119), changés d'un clic.
fn channel_settings(channel: &AdminChannelView, ctx: &Ctx) -> Div {
    let setting = |what: &str, setting: &ChannelSettingView| {
        chip(
            SharedString::from(format!("channel-{what}-{}", channel.id)),
            setting.label.clone(),
            setting.highlighted,
            Some(admin(ctx, setting.action.clone())),
        )
    };
    line()
        .pl(gpui::px(22.))
        .child(setting("history", &channel.history))
        .child(setting("audience", &channel.audience))
        .children(channel.share.as_ref().map(|share| setting("share", share)))
}

fn channel_actions(channel: &AdminChannelView, ctx: &Ctx, cx: &App) -> Div {
    let target = AdminTarget::Channel(channel.id);
    let id = |what: &str| format!("channel-{what}-{}", channel.id);
    let icon = match channel.kind {
        ChannelKindView::Text => "#",
        ChannelKindView::Voice => "\u{266a}",
    };
    line()
        .child(div().w(gpui::px(14.)).child(icon))
        .child(name_or_rename(&channel.name, channel.renaming, ctx, cx))
        .child(caption(channel.category.clone()))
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
        ))
        .child(rename_chip(id("rename"), channel.renaming, target, ctx))
        .child(danger_chip(
            SharedString::from(id("delete")),
            CommonLabel::Delete.text(ctx.lang),
            admin(ctx, AdminIntent::Delete(target)),
        ))
}

/// Membres en ligne : rôle, expulsion, bannissement (F41).
pub(crate) fn members_tab(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .children(view.ban.as_ref().map(|ban| ban_box(ban, ctx, cx)))
        .child(caption(AdminLabel::Online.text(ctx.lang)))
        .children(view.members.iter().map(|member| member_row(member, ctx)))
}

fn member_row(member: &AdminMemberView, ctx: &Ctx) -> Div {
    let id = |what: &str| SharedString::from(format!("member-{what}-{}", member.id));
    let actions = (!member.me).then(|| {
        div()
            .flex()
            .gap_1()
            .child(chip(
                id("role"),
                member.role_change.label.clone(),
                false,
                Some(admin(
                    ctx,
                    AdminIntent::SetRole(member.id, member.role_change.role),
                )),
            ))
            .child(chip(
                id("kick"),
                AdminLabel::KickButton.text(ctx.lang),
                false,
                Some(admin(ctx, AdminIntent::Kick(member.id))),
            ))
            .child(danger_chip(
                id("ban"),
                AdminLabel::StartBan.text(ctx.lang),
                admin(ctx, AdminIntent::StartBan(member.id)),
            ))
    });
    row()
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(member.nickname.clone())),
        )
        .child(caption(member.role.clone()))
        .children(actions)
}

fn ban_box(ban: &BanView, ctx: &Ctx, cx: &App) -> Div {
    let choices = ban.choices.iter().enumerate().map(|(index, option)| {
        chip(
            SharedString::from(format!("ban-choice-{index}")),
            option.label.clone(),
            option.selected,
            Some(admin(ctx, AdminIntent::SelectBan(option.choice))),
        )
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(rgb(theme::INPUT_BG))
        .child(
            div()
                .text_sm()
                .child(AdminText::BanWho(ban.nickname.clone()).text(ctx.lang)),
        )
        .child(div().flex().flex_wrap().gap_1().children(choices))
        .children(ban.custom.as_ref().map(|_| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(caption(AdminLabel::DurationHint.text(ctx.lang)))
                .child(ctx.input(Field::BanDuration, cx))
        }))
        .children(error_text(ban.error.as_ref()))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_1()
                .child(chip(
                    "cancel-ban",
                    CommonLabel::Cancel.text(ctx.lang),
                    false,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(danger_chip(
                    "confirm-ban",
                    AdminLabel::ConfirmBan.text(ctx.lang),
                    admin(ctx, AdminIntent::ConfirmBan),
                )),
        )
}
