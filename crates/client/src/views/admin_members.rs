//! Onglet « Membres » (F41) du menu d'administration : membres en ligne,
//! rôle, expulsion, bannissement.

use disvoice_client_core::app::{AdminIntent, AdminMemberView, AdminView, BanView, Field, Intent};
use disvoice_client_core::i18n::{AdminLabel, AdminText, CommonLabel};
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::admin_lists::{admin, row};
use super::controls::{chip, danger_chip};
use super::widgets::{caption, error_text};

/// Membres en ligne : rôle, expulsion, bannissement (F41).
pub(crate) fn members_tab(view: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .children(view.ban.as_ref().map(|ban| ban_box(ban, ctx, cx)))
        .child(caption(AdminLabel::Online.text(ctx.lang), t))
        .children(view.members.iter().map(|member| member_row(member, ctx)))
}

fn member_row(member: &AdminMemberView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = |what: &str| SharedString::from(format!("member-{what}-{}", member.id));
    let actions = (!member.me).then(|| {
        div()
            .flex()
            .gap(t.space.xs)
            .child(chip(
                id("role"),
                member.role_change.label.clone(),
                false,
                Some(admin(
                    ctx,
                    AdminIntent::SetRole(member.id, member.role_change.role),
                )),
                t,
            ))
            .child(chip(
                id("kick"),
                AdminLabel::KickButton.text(ctx.lang),
                false,
                Some(admin(ctx, AdminIntent::Kick(member.id))),
                t,
            ))
            .child(danger_chip(
                id("ban"),
                AdminLabel::StartBan.text(ctx.lang),
                admin(ctx, AdminIntent::StartBan(member.id)),
                t,
            ))
    });
    row(ctx)
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(member.nickname.clone())),
        )
        .child(caption(member.role.clone(), t))
        .children(actions)
}

fn ban_box(ban: &BanView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let choices = ban.choices.iter().enumerate().map(|(index, option)| {
        chip(
            SharedString::from(format!("ban-choice-{index}")),
            option.label.clone(),
            option.selected,
            Some(admin(ctx, AdminIntent::SelectBan(option.choice))),
            t,
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(
            div()
                .text_size(t.text.sm)
                .child(AdminText::BanWho(ban.nickname.clone()).text(ctx.lang)),
        )
        .child(div().flex().flex_wrap().gap(t.space.xs).children(choices))
        .children(ban.custom.as_ref().map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(t.space.xs)
                .child(caption(AdminLabel::DurationHint.text(ctx.lang), t))
                .child(ctx.input(Field::BanDuration, cx))
        }))
        .children(error_text(ban.error.as_ref(), t))
        .child(ban_buttons(ctx))
}

/// « Annuler » et « Bannir », à droite.
fn ban_buttons(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .justify_end()
        .gap(t.space.xs)
        .child(chip(
            "cancel-ban",
            CommonLabel::Cancel.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(Intent::Cancel)),
            t,
        ))
        .child(danger_chip(
            "confirm-ban",
            AdminLabel::ConfirmBan.text(ctx.lang),
            admin(ctx, AdminIntent::ConfirmBan),
            t,
        ))
}
