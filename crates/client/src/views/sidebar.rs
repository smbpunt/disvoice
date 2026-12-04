//! Barre latérale des serveurs, à la Discord (F05) : icône, pastille d'état,
//! non-lus du serveur (F35) et ses mentions à part (F115), bouton d'ajout
//! (F01).

use disvoice_client_core::app::{Intent, ServerItem};
use gpui::{
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::Ctx;
use super::widgets::{badge_color, mention_pill, unread_pill};
use crate::theme;
use crate::tooltip::Tooltip;

/// Colonne des serveurs.
pub(crate) fn render(servers: &[ServerItem], ctx: &Ctx) -> impl IntoElement {
    div()
        .id("servers")
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .py_3()
        .w(px(72.))
        .h_full()
        .flex_shrink_0()
        .overflow_y_scroll()
        .bg(rgb(theme::SERVERS_BG))
        .children(servers.iter().map(|server| server_icon(server, ctx)))
        .child(add_button(ctx))
}

fn server_icon(server: &ServerItem, ctx: &Ctx) -> impl IntoElement {
    let tooltip = format!("{} — {}", server.name, server.status);
    let background = if server.selected {
        theme::ACCENT
    } else {
        theme::CHANNELS_BG
    };
    div()
        .id(SharedString::from(format!("server-{}", server.id)))
        .relative()
        .size(px(48.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if server.selected { 16. } else { 24. }))
        .bg(rgb(background))
        .text_color(rgb(theme::TEXT))
        .cursor_pointer()
        .hover(|style| style.rounded(px(16.)))
        .child(SharedString::from(server.initials.clone()))
        .child(status_dot(server))
        .children(
            server
                .unread
                .as_deref()
                .map(|count| unread_pill(count).absolute().bottom(px(-2.)).right(px(-4.))),
        )
        .children(
            server
                .mentions
                .as_deref()
                .map(|count| mention_pill(count).absolute().bottom(px(-2.)).left(px(-4.))),
        )
        .tooltip(Tooltip::text(tooltip))
        .on_click(ctx.intents.on_click(Intent::SelectServer(server.id)))
}

fn status_dot(server: &ServerItem) -> impl IntoElement {
    div()
        .absolute()
        .top(px(-2.))
        .right(px(-2.))
        .size(px(12.))
        .rounded_full()
        .border_2()
        .border_color(rgb(theme::SERVERS_BG))
        .bg(rgb(badge_color(server.badge)))
}

fn add_button(ctx: &Ctx) -> impl IntoElement {
    div()
        .id("add-server")
        .size(px(48.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(24.))
        .bg(rgb(theme::CHANNELS_BG))
        .text_color(rgb(theme::ONLINE))
        .text_xl()
        .cursor_pointer()
        .hover(|style| {
            style
                .rounded(px(16.))
                .bg(rgb(theme::ONLINE))
                .text_color(rgb(0xffffff))
        })
        .child("+")
        .tooltip(Tooltip::text("Ajouter un serveur"))
        .on_click(ctx.intents.on_click(Intent::OpenAddServer))
}
