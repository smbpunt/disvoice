//! Partie principale : accueil (F150), ou invitation à ajouter un serveur
//! quand il n'y en a aucun, serveur hors ligne, ou canaux et chat d'un
//! serveur synchronisé ; bandeaux d'information, et rappel du partage
//! regardé dans sa fenêtre à part (F154).

use disvoice_client_core::app::{AppView, Intent, MainView, OfflineView, ShareIntent};
use disvoice_client_core::i18n::{CommonLabel, HomeLabel, ServersLabel, ViewerLabel};
use gpui::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div, rgb};

use super::controls::chip;
use super::widgets::{ButtonKind, button, link};
use super::{Ctx, channels, chat, home};
use crate::theme;

/// Tout ce qui est à droite de la barre des serveurs.
pub(crate) fn render(view: &AppView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let body = match &view.main {
        MainView::Empty => with_reminder(
            centered(
                HomeLabel::NoServer.text(ctx.lang),
                HomeLabel::NoServerHint.text(ctx.lang),
            )
            .child(local_actions(ctx)),
            view,
            ctx,
        ),
        MainView::Home(page) => with_reminder(home::render(page, view, ctx), view, ctx),
        MainView::Offline(offline) => with_reminder(offline_view(offline, ctx), view, ctx),
        MainView::Server(server) => div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(channels::render(server, view, ctx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(share_reminder(view, ctx))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .child(chat::render(server, ctx, cx)),
                    ),
            ),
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
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(Intent::DismissNotice),
        ))
}

/// Écran sans chat (accueil, aucun serveur, serveur hors ligne) : le
/// rappel du partage passe au-dessus.
fn with_reminder(body: Div, view: &AppView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .children(share_reminder(view, ctx))
        .child(body.flex_1().min_h_0())
}

/// Partage regardé dans sa fenêtre à part : rappel au-dessus du chat, avec
/// « Ramener », tant que la vue le donne (F154).
fn share_reminder(view: &AppView, ctx: &Ctx) -> Option<Div> {
    let reminder = view.share.viewer.as_ref()?.reminder.as_ref()?;
    Some(
        div()
            .flex()
            .justify_between()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .bg(rgb(theme::CHANNELS_BG))
            .text_sm()
            .child(SharedString::from(reminder.clone()))
            .child(chip(
                "share-reminder-bring-back",
                ViewerLabel::BringBack.text(ctx.lang),
                false,
                Some(ctx.intents.on_click(Intent::Share(ShareIntent::BringBack))),
            )),
    )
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
            .children(offline.can_reconnect.then(|| {
                button(
                    "reconnect",
                    ServersLabel::Retry.text(ctx.lang),
                    ButtonKind::Primary,
                    reconnect,
                )
            }))
            .child(button(
                "remove-offline",
                ServersLabel::RemoveThisServer.text(ctx.lang),
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(Intent::RemoveServer(offline.server))),
            ))
            .child(settings_button(ctx)),
    )
}

/// Page de réglages, accessible sans serveur (pour importer son identité
/// sur un nouveau poste, par exemple).
fn local_actions(ctx: &Ctx) -> Div {
    div().flex().gap_2().mt_4().child(settings_button(ctx))
}

fn settings_button(ctx: &Ctx) -> impl IntoElement {
    button(
        "open-settings",
        CommonLabel::Settings.text(ctx.lang),
        ButtonKind::Secondary,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
    )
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
