//! "Membres" tab (F41) of the administration menu: online members,
//! role, kick, ban.

use disvoice_client_core::app::{
    AdminIntent, AdminMemberIntent, AdminMemberView, AdminMembersView, BanView, Field, Intent,
};
use disvoice_client_core::i18n::{AdminLabel, AdminText, CommonLabel};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::admin_lists::{admin, row};
use super::controls::{chip, danger_chip};
use super::widgets::{caption, error_text};

/// Online members: role, kick, ban (F41).
pub(crate) fn members_tab(view: &AdminMembersView, ctx: &Ctx, cx: &App) -> Div {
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
                    AdminIntent::Members(AdminMemberIntent::SetRole(
                        member.id,
                        member.role_change.role,
                    )),
                )),
                t,
            ))
            .child(chip(
                id("kick"),
                AdminLabel::KickButton.text(ctx.lang),
                false,
                Some(admin(
                    ctx,
                    AdminIntent::Members(AdminMemberIntent::Kick(member.id)),
                )),
                t,
            ))
            .child(danger_chip(
                id("ban"),
                AdminLabel::StartBan.text(ctx.lang),
                admin(
                    ctx,
                    AdminIntent::Members(AdminMemberIntent::StartBan(member.id)),
                ),
                t,
            ))
    });
    row(ctx)
        .child(
            div().flex_1().min_w_0().flex().child(
                // Only the name opens the card, not the room beside it.
                div()
                    .id(id("card"))
                    .min_w_0()
                    .truncate()
                    .cursor_pointer()
                    .on_click(ctx.intents.on_open_card(member.card))
                    .child(SharedString::from(member.nickname.clone())),
            ),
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
            Some(admin(
                ctx,
                AdminIntent::Members(AdminMemberIntent::SelectBan(option.choice)),
            )),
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

/// "Annuler" and "Bannir", on the right.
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
            admin(ctx, AdminIntent::Members(AdminMemberIntent::ConfirmBan)),
            t,
        ))
}
