//! Colonne des canaux : nom du serveur, canaux par catégories (F10, F11),
//! participants des canaux vocaux (F12), non-lus par canal (F35), et en
//! bas le panneau de l'utilisateur (les commandes vocales s'y ajouteront).

use disvoice_client_core::app::{ChannelGroup, ChannelItem, ChannelKindView, Intent, ServerView};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::Ctx;
use super::widgets::{caption, link, unread_pill};
use crate::theme;

/// Colonne des canaux d'un serveur synchronisé.
pub(crate) fn render(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w(px(240.))
        .h_full()
        .flex_shrink_0()
        .bg(rgb(theme::CHANNELS_BG))
        .child(header(server, ctx))
        .child(
            div()
                .id("channels")
                .flex_1()
                .overflow_y_scroll()
                .px_2()
                .py_3()
                .children(server.groups.iter().map(|group| group_view(group, ctx))),
        )
        .child(user_panel(server))
}

fn header(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(48.))
        .px_4()
        .border_b_1()
        .border_color(rgb(theme::SERVERS_BG))
        .child(
            div()
                .text_color(rgb(theme::TEXT))
                .truncate()
                .child(SharedString::from(server.name.clone())),
        )
        .child(link(
            "remove-server",
            "Retirer",
            ctx.intents.on_click(Intent::RemoveServer(server.id)),
        ))
}

fn group_view(group: &ChannelGroup, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .mb_3()
        .children(
            group
                .name
                .as_ref()
                .map(|name| caption(name.to_uppercase()).px_2().mb_1()),
        )
        .children(
            group
                .channels
                .iter()
                .map(|channel| channel_view(channel, ctx)),
        )
}

fn channel_view(channel: &ChannelItem, ctx: &Ctx) -> Div {
    let icon = match channel.kind {
        ChannelKindView::Text => "#",
        ChannelKindView::Voice => "\u{266a}",
    };
    let strong = channel.selected || channel.unread.is_some();
    let row = div()
        .id(SharedString::from(format!("channel-{}", channel.id)))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_color(rgb(if strong { theme::TEXT } else { theme::MUTED }))
        .when(channel.selected, |row| row.bg(rgb(theme::HOVER_BG)))
        .hover(|style| style.bg(rgb(theme::HOVER_BG)))
        .child(div().w(px(14.)).child(icon))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(channel.name.clone())),
        )
        .children(channel.unread.as_deref().map(unread_pill))
        .on_click(ctx.intents.on_click(Intent::SelectChannel(channel.id)));
    div()
        .child(row)
        .children(channel.participants.iter().map(|name| participant(name)))
}

/// Participant d'un canal vocal, sous son nom (F12).
fn participant(name: &str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .pl(px(30.))
        .py(px(2.))
        .text_sm()
        .text_color(rgb(theme::MUTED))
        .child(div().size(px(6.)).rounded_full().bg(rgb(theme::ONLINE)))
        .child(SharedString::from(name.to_owned()))
}

fn user_panel(server: &ServerView) -> impl IntoElement {
    let role = if server.admin { "admin" } else { "membre" };
    div()
        .flex()
        .flex_col()
        .px_3()
        .py_2()
        .bg(rgb(theme::SERVERS_BG))
        .child(
            div()
                .text_sm()
                .text_color(rgb(theme::TEXT))
                .child(SharedString::from(server.me.clone())),
        )
        .child(caption(role))
}
