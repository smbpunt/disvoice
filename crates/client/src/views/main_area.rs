//! Partie principale : accueil (F150), ou invitation à ajouter un serveur
//! quand il n'y en a aucun, onglet « Vos serveurs » (F164), serveur hors
//! ligne, ou un serveur synchronisé : salons avec « ← Accueil » (F165,
//! F180), chat ou vue d'appel au centre (F181, F184) et colonne de
//! droite, membres en ligne ou épinglés (F183, F218) ; bandeaux
//! d'information, et rappel du partage regardé dans sa fenêtre à part
//! (F154).

use disvoice_client_core::app::{
    AppView, CenterView, Intent, MainView, OfflineView, ServerView, ShareIntent,
};
use disvoice_client_core::i18n::{CommonLabel, HomeLabel, ServersLabel, ViewerLabel, WelcomeLabel};
use gpui::{App, Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::controls::chip;
use super::widgets::{ButtonKind, LinkGround, button, link_on, panel, two_tone};
use super::{Ctx, call, call_bar, channels, chat, home, servers, side_panel, top_bar};
use crate::theme::Theme;

/// Tout ce qui est sous la barre du haut, ou tout l'écran d'un serveur.
pub(crate) fn render(view: &AppView, ctx: &Ctx, cx: &App) -> impl IntoElement {
    let t = ctx.theme;
    let body = match &view.main {
        MainView::Empty => with_reminder(
            centered(
                WelcomeLabel::Welcome.text(ctx.lang),
                HomeLabel::NoServerHint.text(ctx.lang),
                t,
            )
            .child(local_actions(ctx)),
            view,
            ctx,
        ),
        MainView::Home(page) => with_reminder(home::render(page, ctx), view, ctx),
        MainView::Servers(library) => with_reminder(servers::render(library, ctx, cx), view, ctx),
        MainView::Offline(offline) => with_reminder(offline_view(offline, ctx), view, ctx),
        MainView::Server(server) => server_view(server, view, ctx, cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .flex_1()
        .h_full()
        .min_w_0()
        .children(view.notice.as_ref().map(|notice| notice_bar(notice, ctx)))
        .children(banner(view, t))
        .child(body.flex_1().min_h_0())
}

/// Serveur synchronisé : colonne des salons, au centre le chat dans son
/// panneau ou la vue d'appel sur le fond, sous le rappel du partage et
/// au-dessus de la barre d'appel, dont le bas est celui des colonnes (R1),
/// puis la colonne de droite (F183).
fn server_view(server: &ServerView, view: &AppView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let center = match &server.center {
        CenterView::Call(shown) => call::render(shown, ctx),
        CenterView::Chat(_) | CenterView::NoChannel => panel(t)
            .flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(chat::render(server, ctx, cx)),
    };
    div()
        .flex()
        .gap(t.space.md)
        .flex_1()
        .min_h_0()
        .child(channels::render(server, view, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.md)
                .flex_1()
                .min_w_0()
                .h_full()
                .children(share_reminder(view, ctx))
                .child(center.flex_1().min_h_0())
                .children(call_bar::render(view, ctx)),
        )
        .child(side_panel::render(server, ctx))
}

fn notice_bar(notice: &str, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .justify_between()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.xl)
        .bg(t.color.danger)
        .text_size(t.text.md)
        .text_color(t.color.on_danger)
        .child(SharedString::from(notice.to_owned()))
        .child(link_on(
            "dismiss-notice",
            CommonLabel::Close.text(ctx.lang),
            ctx.intents.on_click(Intent::DismissNotice),
            LinkGround::Danger,
            t,
        ))
}

/// Écran sans chat (accueil, aucun serveur, serveur hors ligne) : le
/// rappel du partage passe au-dessus.
fn with_reminder(body: Div, view: &AppView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(ctx.theme.space.md)
        .children(share_reminder(view, ctx))
        .child(body.flex_1().min_h_0())
}

/// Partage regardé dans sa fenêtre à part : rappel au-dessus du chat, avec
/// « Ramener », tant que la vue le donne (F154).
fn share_reminder(view: &AppView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let reminder = view.share.viewer.as_ref()?.reminder.as_ref()?;
    Some(
        panel(t)
            .flex()
            .flex_none()
            .justify_between()
            .items_center()
            .gap(t.space.md)
            .px(t.space.x2l)
            .py(t.space.md)
            .rounded(t.radius.xl)
            .text_size(t.text.md)
            .child(SharedString::from(reminder.clone()))
            .child(chip(
                "share-reminder-bring-back",
                ViewerLabel::BringBack.text(ctx.lang),
                false,
                Some(ctx.intents.on_click(Intent::Share(ShareIntent::BringBack))),
                t,
            )),
    )
}

/// Reconnexion en cours sur le serveur affiché.
fn banner(view: &AppView, t: &Theme) -> Option<Div> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    let text = server.banner.as_ref()?;
    Some(
        div()
            .flex_none()
            .px(t.space.x2l)
            .py(t.space.sm)
            .rounded(t.radius.xl)
            .bg(t.color.pending_soft)
            .text_size(t.text.md)
            .font_weight(t.weight.medium)
            .text_color(t.color.pending_ink)
            .child(SharedString::from(text.clone())),
    )
}

fn offline_view(offline: &OfflineView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let reconnect = offline
        .can_reconnect
        .then(|| ctx.intents.on_click(Intent::Reconnect(offline.server)));
    let page = centered(&offline.title, &offline.status, t).child(
        div()
            .flex()
            .gap(t.space.md)
            .mt(t.space.x2l)
            .children(offline.can_reconnect.then(|| {
                button(
                    "reconnect",
                    ServersLabel::Retry.text(ctx.lang),
                    ButtonKind::Primary,
                    reconnect,
                    t,
                )
            }))
            .child(button(
                "remove-offline",
                ServersLabel::RemoveThisServer.text(ctx.lang),
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(Intent::RemoveServer(offline.server))),
                t,
            ))
            .child(settings_button(ctx)),
    );
    // Hors ligne, le serveur s'ouvre sur son état, avec « ← Accueil »
    // (F165).
    panel(t)
        .flex()
        .flex_col()
        .child(top_bar::back_home(ctx))
        .child(page.flex_1().min_h_0())
}

/// Ajout d'un serveur (F01) et page de réglages, accessible sans serveur
/// (pour importer son identité sur un nouveau poste, par exemple).
fn local_actions(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .gap(t.space.md)
        .mt(t.space.x2l)
        .child(button(
            "empty-add-server",
            ServersLabel::AddServer.text(ctx.lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::OpenAddServer)),
            t,
        ))
        .child(settings_button(ctx))
}

fn settings_button(ctx: &Ctx) -> impl IntoElement {
    button(
        "open-settings",
        CommonLabel::Settings.text(ctx.lang),
        ButtonKind::Secondary,
        Some(ctx.intents.on_click(Intent::OpenSettings)),
        ctx.theme,
    )
}

/// Écran vide, au centre : titre en deux tons (F158).
fn centered(title: &str, text: &str, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(t.space.md)
        .size_full()
        .child(
            two_tone(title.to_owned(), text.to_owned(), t.text.title, t)
                .items_center()
                .text_center(),
        )
}
