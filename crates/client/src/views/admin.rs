//! Menu d'administration (F13, F26, F40, F41) : onglets, refus du serveur,
//! confirmation des actions destructrices, nom et mot de passe du serveur.
//! Les listes des onglets « Canaux » et « Membres » sont dans
//! [`super::admin_lists`].

use disvoice_client_core::app::{AdminIntent, AdminTab, AdminView, Field, Intent};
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
    card(&format!("Administration — {}", admin.title))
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
            "Fermer",
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::Cancel)),
        )))
}

fn tabs(current: AdminTab, ctx: &Ctx) -> Div {
    let tab = |id: &'static str, label: &'static str, tab: AdminTab| {
        chip(
            id,
            label,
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
        .child(tab("tab-channels", "Canaux", AdminTab::Channels))
        .child(tab("tab-members", "Membres", AdminTab::Members))
        .child(tab("tab-server", "Serveur", AdminTab::Server))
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
                    "Annuler",
                    false,
                    Some(ctx.intents.on_click(Intent::Cancel)),
                ))
                .child(
                    chip(
                        "confirm-pending",
                        "Confirmer",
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
            "Nom du serveur",
            ctx.input(Field::ServerName, cx),
            None,
        ))
        .child(buttons().child(button(
            "rename-server",
            "Renommer le serveur",
            ButtonKind::Primary,
            action(AdminIntent::RenameServer),
        )))
        .child(caption(admin.access.to_uppercase()))
        .child(labeled(
            "Nouveau mot de passe",
            ctx.input(Field::ServerPassword, cx),
            None,
        ))
        .child(
            buttons()
                .child(button(
                    "make-public",
                    "Rendre public",
                    ButtonKind::Secondary,
                    action(AdminIntent::MakePublic),
                ))
                .child(button(
                    "set-password",
                    "Définir le mot de passe",
                    ButtonKind::Primary,
                    action(AdminIntent::SetPassword),
                )),
        )
}
