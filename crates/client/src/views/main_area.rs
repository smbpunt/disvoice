//! Partie principale : invitation à ajouter un serveur, serveur hors ligne,
//! ou canaux et chat d'un serveur synchronisé ; bandeaux d'information.

use disvoice_client_core::app::{AppView, Intent, MainView, OfflineView};
use gpui::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, rgb};

use super::widgets::{ButtonKind, button, link};
use super::{Ctx, channels, chat};
use crate::theme;

/// Tout ce qui est à droite de la barre des serveurs.
pub(crate) fn render(view: &AppView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let body = match &view.main {
        MainView::Empty => centered(
            "Aucun serveur",
            "Ajoutez un serveur avec le bouton + de la barre de gauche.",
        )
        .child(local_actions(ctx)),
        MainView::Offline(offline) => offline_view(offline, ctx),
        MainView::Server(server) => div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(channels::render(server, view, ctx))
            .child(chat::render(server, ctx, cx)),
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w_0()
        .bg(rgb(theme::CHAT_BG))
        .children(view.notice.as_ref().map(|notice| notice_bar(notice, ctx)))
        .children(banner(view))
        .child(body.flex_1().min_h_0())
}

fn notice_bar(notice: &str, ctx: &Ctx) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .items_center()
        .px_4()
        .py_2()
        .bg(rgb(theme::DANGER))
        .text_sm()
        .text_color(rgb(0xffffff))
        .child(SharedString::from(notice.to_owned()))
        .child(link(
            "dismiss-notice",
            "Fermer",
            ctx.intents.on_click(Intent::DismissNotice),
        ))
}

/// Reconnexion en cours sur le serveur affiché.
fn banner(view: &AppView) -> Option<Div> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let text = server.banner.as_ref()?;
    Some(
        div()
            .px_4()
            .py_1()
            .bg(rgb(theme::PENDING))
            .text_sm()
            .text_color(rgb(theme::SERVERS_BG))
            .child(SharedString::from(text.clone())),
    )
}

fn offline_view(offline: &OfflineView, ctx: &Ctx) -> Div {
    let reconnect = offline
        .can_reconnect
        .then(|| ctx.intents.on_click(Intent::Reconnect(offline.server)));
    centered(&offline.title, &offline.status).child(
        div()
            .flex()
            .gap_2()
            .mt_4()
            .children(
                offline
                    .can_reconnect
                    .then(|| button("reconnect", "Réessayer", ButtonKind::Primary, reconnect)),
            )
            .child(button(
                "remove-offline",
                "Retirer ce serveur",
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(Intent::RemoveServer(offline.server))),
            )),
    )
}

/// Réglages et identité, accessibles sans serveur (pour importer son
/// identité sur un nouveau poste, par exemple).
fn local_actions(ctx: &Ctx) -> Div {
    div()
        .flex()
        .gap_2()
        .mt_4()
        .child(button(
            "empty-settings",
            "Réglages audio",
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::OpenSettings)),
        ))
        .child(button(
            "empty-identity",
            "Identité",
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::OpenIdentity)),
        ))
}

fn centered(title: &str, text: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .size_full()
        .child(
            div()
                .text_xl()
                .text_color(rgb(theme::TEXT))
                .child(SharedString::from(title.to_owned())),
        )
        .child(
            div()
                .text_color(rgb(theme::MUTED))
                .child(SharedString::from(text.to_owned())),
        )
}
