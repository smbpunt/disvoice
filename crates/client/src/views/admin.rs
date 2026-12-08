//! Menu d'administration (F13, F26, F40, F41) : onglets, refus du serveur,
//! confirmation des actions destructrices, nom et mot de passe du serveur.
//! Les listes des onglets « Canaux » et « Membres » sont dans
//! [`super::admin_lists`].

use disvoice_client_core::app::{AdminIntent, AdminTab, AdminView, Field, Intent};
use disvoice_client_core::i18n::{AdminLabel, AdminText, CommonLabel};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::Ctx;
use super::admin_lists;
use super::controls::chip;
use super::modals::{buttons, card, labeled};
use super::widgets::{ButtonKind, button, caption, error_text};
use crate::theme;

/// Carte du menu d'administration.
pub(crate) fn render(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let body = match admin.tab {
        AdminTab::Channels => admin_lists::channels_tab(admin, ctx, cx),
        AdminTab::Members => admin_lists::members_tab(admin, ctx, cx),
        AdminTab::Server => server_tab(admin, ctx, cx),
    };
    card(&AdminText::Title(admin.title.clone()).text(ctx.lang))
        .w(px(640.))
        .child(tabs(admin.tab, ctx))
        .children(error_text(admin.error.as_ref()))
        .children(admin.confirm.as_ref().map(|text| confirm(text, ctx)))
        .child(
            div()
                .id("admin-body")
                .max_h(px(440.))
                .overflow_y_scroll()
                .child(body),
        )
        .child(buttons().child(button(
            "close-admin",
            CommonLabel::Close.text(ctx.lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

fn tabs(current: AdminTab, ctx: &Ctx) -> Div {
    let tab = |id: &'static str, label: AdminLabel, tab: AdminTab| {
        chip(
            id,
            label.text(ctx.lang),
            current == tab,
            Some(
                ctx.intents
                    .on_click(Intent::Admin(AdminIntent::ShowTab(tab))),
            ),
        )
    };
    div()
        .flex()
        .gap_2()
        .child(tab(
            "tab-channels",
            AdminLabel::ChannelsTab,
            AdminTab::Channels,
        ))
        .child(tab(
            "tab-members",
            AdminLabel::MembersTab,
            AdminTab::Members,
        ))
        .child(tab("tab-server", AdminLabel::ServerTab, AdminTab::Server))
}

/// Confirmation avant une suppression ou une expulsion.
fn confirm(text: &str, ctx: &Ctx) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(rgb(theme::INPUT_BG))
        .child(
            div()
                .text_sm()
                .whitespace_normal()
                .child(SharedString::from(text.to_owned())),
        )
        .child(
            div()
                .flex()
                .gap_1()
                .child(chip(
                    "cancel-pending",
                    CommonLabel::Cancel.text(ctx.lang),
                    false,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(
                    chip(
                        "confirm-pending",
                        CommonLabel::Confirm.text(ctx.lang),
                        true,
                        Some(ctx.intents.on_click(Intent::Admin(AdminIntent::Confirm))),
                    )
                    .bg(rgb(theme::DANGER)),
                ),
        )
}

/// Nom et mot de passe du serveur.
fn server_tab(admin: &AdminView, ctx: &Ctx, cx: &App) -> Div {
    let action = |action| Some(ctx.intents.on_click(Intent::Admin(action)));
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(labeled(
            AdminLabel::ServerName.text(ctx.lang),
            ctx.input(Field::ServerName, cx),
            None,
        ))
        .child(buttons().child(button(
            "rename-server",
            AdminLabel::RenameServer.text(ctx.lang),
            ButtonKind::Primary,
            action(AdminIntent::RenameServer),
        )))
        .child(caption(admin.access.to_uppercase()))
        .child(labeled(
            AdminLabel::NewPassword.text(ctx.lang),
            ctx.input(Field::ServerPassword, cx),
            None,
        ))
        .child(
            buttons()
                .child(button(
                    "make-public",
                    AdminLabel::MakePublic.text(ctx.lang),
                    ButtonKind::Secondary,
                    action(AdminIntent::MakePublic),
                ))
                .child(button(
                    "set-password",
                    AdminLabel::SetPassword.text(ctx.lang),
                    ButtonKind::Primary,
                    action(AdminIntent::SetPassword),
                )),
        )
}
