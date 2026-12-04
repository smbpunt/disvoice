//! Colonne des canaux : nom du serveur et son menu (F65, dont la copie du
//! lien d'invitation F104), canaux par
//! catégories (F10, F11), participants des canaux vocaux et qui parle (F12,
//! F25), non-lus par canal (F35), et en bas le panneau vocal et utilisateur.

use disvoice_client_core::app::{
    AppView, ChannelGroup, ChannelItem, ChannelKindView, Intent, ParticipantView, ServerMenuItem,
    ServerView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClipboardItem, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};

use super::widgets::{caption, link, unread_pill};
use super::{Ctx, user_panel};
use crate::theme;
use crate::tooltip::Tooltip;

/// Colonne des canaux d'un serveur synchronisé.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    div()
        .relative()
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
        .child(user_panel::render(server, view, ctx))
        .children(
            server
                .menu
                .as_deref()
                .map(|items| server_menu(items, server.invite.as_deref(), ctx)),
        )
}

/// Nom du serveur, qui ouvre ou ferme son menu (F65), et « Retirer ».
fn header(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    let arrow = if server.menu.is_some() {
        "\u{25b4}"
    } else {
        "\u{25be}"
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .h(px(48.))
        .px_4()
        .border_b_1()
        .border_color(rgb(theme::SERVERS_BG))
        .child(
            div()
                .id("server-menu")
                .flex()
                .items_center()
                .gap_1()
                .min_w_0()
                .cursor_pointer()
                .text_color(rgb(theme::TEXT))
                .hover(|style| style.text_color(rgb(0xffffff)))
                .child(
                    div()
                        .truncate()
                        .child(SharedString::from(server.name.clone())),
                )
                .child(div().text_xs().child(arrow))
                .tooltip(Tooltip::text("Menu du serveur"))
                .on_click(ctx.intents.on_click(Intent::ToggleServerMenu)),
        )
        .child(link(
            "remove-server",
            "Retirer",
            ctx.intents.on_click(Intent::RemoveServer(server.id)),
        ))
}

/// Menu ouvert sous le nom du serveur, par-dessus la liste des canaux :
/// ses entrées dépendent du rôle (F65). « Copier le lien d'invitation »
/// écrit `invite` dans le presse-papiers avant de transmettre l'action.
fn server_menu(items: &[ServerMenuItem], invite: Option<&str>, ctx: &Ctx) -> impl IntoElement {
    div()
        .absolute()
        .top(px(52.))
        .left(px(8.))
        .right(px(8.))
        .flex()
        .flex_col()
        .p_1()
        .rounded_md()
        .bg(rgb(theme::SERVERS_BG))
        .shadow_lg()
        .children(items.iter().map(|&item| {
            let intents = ctx.intents.clone();
            let copied = match item {
                ServerMenuItem::CopyInvite => invite.map(str::to_owned),
                ServerMenuItem::Administration | ServerMenuItem::AdminToken => None,
            };
            div()
                .id(SharedString::from(format!("server-menu-{item:?}")))
                .px_2()
                .py_1()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .text_color(rgb(theme::TEXT))
                .hover(|style| style.bg(rgb(theme::ACCENT)))
                .child(item.label())
                .on_click(move |_, _, cx| {
                    if let Some(link) = &copied {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    }
                    intents.send(item.intent());
                })
        }))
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
    let strong = channel.selected || channel.unread.is_some() || channel.in_voice;
    let color = match (channel.in_voice, strong) {
        (true, _) => theme::ONLINE,
        (false, true) => theme::TEXT,
        (false, false) => theme::MUTED,
    };
    let chat = (channel.kind == ChannelKindView::Voice).then(|| {
        link(
            SharedString::from(format!("chat-{}", channel.id)),
            "chat",
            ctx.intents.on_click_here(Intent::SelectChannel(channel.id)),
        )
    });
    let row = div()
        .id(SharedString::from(format!("channel-{}", channel.id)))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_color(rgb(color))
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
        .children(chat)
        .on_click(ctx.intents.on_click(channel.action.clone()));
    div().child(row).children(
        channel
            .participants
            .iter()
            .map(|participant| participant_view(participant, ctx)),
    )
}

/// Participant d'un canal vocal, sous son nom (F12) : contour vert quand il
/// parle (F25) ; un clic ouvre sa fiche (volume, F24).
fn participant_view(participant: &ParticipantView, ctx: &Ctx) -> impl IntoElement {
    let ring = if participant.speaking {
        theme::ONLINE
    } else {
        theme::CHANNELS_BG
    };
    div()
        .id(SharedString::from(format!(
            "participant-{}",
            participant.user
        )))
        .flex()
        .items_center()
        .gap_2()
        .pl(px(26.))
        .py(px(2.))
        .text_sm()
        .cursor_pointer()
        .text_color(rgb(if participant.speaking {
            theme::TEXT
        } else {
            theme::MUTED
        }))
        .hover(|style| style.text_color(rgb(theme::TEXT)))
        .child(
            div()
                .size(px(12.))
                .rounded_full()
                .border_2()
                .border_color(rgb(ring))
                .bg(rgb(theme::HOVER_BG)),
        )
        .child(SharedString::from(participant.label.clone()))
        .tooltip(Tooltip::text("Volume de cet utilisateur"))
        .on_click(ctx.intents.on_click(Intent::OpenUser(participant.user)))
}
