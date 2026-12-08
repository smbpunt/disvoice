//! Colonne des salons (F180) : « ← Accueil » (F165), le serveur (initiales,
//! nom, « {n} en ligne ») et son menu (F65, dont la copie du lien
//! d'invitation F104), canaux par catégories (F10, F11), participants des
//! canaux vocaux et leur nombre, qui parle (F12, F25), leur état
//! micro/casque et la coupure par un admin en icônes (F109, F140), non-lus
//! par canal (F35) et mentions à part (F115), partages d'écran en cours
//! (F120, F124), et en bas le panneau utilisateur.

use disvoice_client_core::app::{
    AppView, ChannelGroup, ChannelItem, ChannelKindView, Intent, ServerMenuItem, ServerView,
    ShareIntent, ShareItemView,
};
use disvoice_client_core::i18n::{ChatText, CommonLabel, ServersLabel, ShareLabel, ViewerLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClipboardItem, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::{chip, danger_chip};
use super::widgets::{
    caption, floating_menu, link, mention_pill, monogram_tile, panel, raised, section_label,
    unread_pill,
};
use super::{Ctx, participants, top_bar, user_panel};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Colonne des canaux d'un serveur synchronisé.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    panel(t)
        .relative()
        .flex()
        .flex_col()
        .w(t.size.channels_column)
        .h_full()
        .flex_shrink_0()
        .child(top_bar::back_home(ctx))
        .child(header(server, ctx))
        .child(
            div()
                .id("channels")
                .flex_1()
                .overflow_y_scroll()
                .px(t.space.md)
                .py(t.space.xl)
                .children(server.groups.iter().map(|group| group_view(group, ctx))),
        )
        .child(user_panel::render(server, view, ctx))
        .children(
            server
                .menu
                .as_deref()
                .map(|items| floating_menu(server_menu(items, server.invite.as_deref(), ctx))),
        )
}

/// Le serveur : ses initiales, son nom qui ouvre ou ferme son menu,
/// « {n} en ligne » (F180), et « Retirer ».
fn header(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .h(t.size.header)
        .flex_none()
        .px(t.space.x2l)
        .border_b(t.size.border)
        .border_color(t.color.divider)
        .child(monogram_tile(&server.monogram, t))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(menu_toggle(server, ctx))
                .child(caption(server.online.clone(), t).truncate()),
        )
        .child(link(
            "remove-server",
            CommonLabel::Remove.text(ctx.lang),
            ctx.intents.on_click(Intent::RemoveServer(server.id)),
            t,
        ))
}

/// Nom du serveur, qui ouvre ou ferme son menu (F65).
fn menu_toggle(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let arrow = if server.menu.is_some() {
        "\u{25b4}"
    } else {
        "\u{25be}"
    };
    let hover = t.color.accent_text;
    div()
        .id("server-menu")
        .flex()
        .items_center()
        .gap(t.space.xs)
        .min_w_0()
        .cursor_pointer()
        .text_size(t.text.xl)
        .font_weight(t.weight.semibold)
        .text_color(t.color.text)
        .hover(move |style| style.text_color(hover))
        .child(
            div()
                .truncate()
                .child(SharedString::from(server.name.clone())),
        )
        .child(div().text_size(t.text.caption).child(arrow))
        .tooltip(Tooltip::text(ServersLabel::ServerMenu.text(ctx.lang)))
        .on_click(ctx.intents.on_click(Intent::ToggleServerMenu))
}

/// Menu ouvert sous le nom du serveur, par-dessus la liste des canaux :
/// ses entrées dépendent du rôle (F65). « Copier le lien d'invitation »
/// écrit `invite` dans le presse-papiers avant de transmettre l'action.
fn server_menu(items: &[ServerMenuItem], invite: Option<&str>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let hover = t.color.hover;
    raised(t)
        .absolute()
        .top(t.size.header)
        .left(t.space.md)
        .right(t.space.md)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        .children(items.iter().map(|&item| {
            let intents = ctx.intents.clone();
            let copied = match item {
                ServerMenuItem::CopyInvite => invite.map(str::to_owned),
                ServerMenuItem::Administration | ServerMenuItem::AdminToken => None,
            };
            div()
                .id(SharedString::from(format!("server-menu-{item:?}")))
                .px(t.space.lg)
                .py(t.space.sm)
                .rounded(t.radius.md)
                .text_size(t.text.md)
                .cursor_pointer()
                .text_color(t.color.text)
                .hover(move |style| style.bg(hover))
                .child(item.text(ctx.lang))
                .on_click(move |_, _, cx| {
                    if let Some(link) = &copied {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    }
                    intents.send(item.intent());
                })
        }))
}

fn group_view(group: &ChannelGroup, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .mb(t.space.xl)
        .children(
            group
                .name
                .as_ref()
                .map(|name| section_label(name, t).px(t.space.lg).py(t.space.sm)),
        )
        .children(
            group
                .channels
                .iter()
                .map(|channel| channel_view(channel, ctx)),
        )
}

/// Canal, puis les participants d'un canal vocal.
fn channel_view(channel: &ChannelItem, ctx: &Ctx) -> Div {
    div()
        .child(channel_row(channel, ctx))
        .children(
            channel
                .participants
                .iter()
                .map(|participant| participants::row(participant, ctx)),
        )
        .children(channel.shares.iter().map(|share| share_row(share, ctx)))
}

/// Partage en cours dans ce canal (F120) : « Regarder », « Arrêter » pour
/// un admin (F124), « sans son » (F122).
fn share_row(share: &ShareItemView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let id = |what: &str| SharedString::from(format!("share-{what}-{}", share.sharer));
    let action = |intent| ctx.intents.on_click_here(Intent::Share(intent));
    let watch = if share.watching {
        chip(
            id("watching"),
            ViewerLabel::StopWatching.text(ctx.lang),
            true,
            Some(action(ShareIntent::StopWatching)),
            t,
        )
    } else {
        chip(
            id("watch"),
            ViewerLabel::Watch.text(ctx.lang),
            false,
            share
                .can_watch
                .then(|| action(ShareIntent::Watch(share.sharer))),
            t,
        )
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .pl(t.size.indent)
        .py(t.space.hair)
        .text_size(t.text.caption)
        .text_color(t.color.online_text)
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(share.label.clone())),
        )
        .when(share.silent, |row| {
            row.child(caption(ViewerLabel::SilentInList.text(ctx.lang), t))
        })
        .when(share.can_watch || share.watching, |row| row.child(watch))
        .when(share.can_stop, |row| {
            row.child(danger_chip(
                id("stop"),
                ShareLabel::Stop.text(ctx.lang),
                action(ShareIntent::StopOther(share.sharer)),
                t,
            ))
        })
}

/// Couleur du nom : encre d'accent dans le vocal où l'on est, pleine s'il
/// y a du nouveau ou s'il est affiché, atténuée sinon.
fn channel_color(channel: &ChannelItem, t: &Theme) -> Hsla {
    let strong = channel.selected || channel.unread.is_some() || channel.mentions.is_some();
    match (channel.in_voice, strong) {
        (true, _) => t.color.accent_ink,
        (false, true) => t.color.text,
        (false, false) => t.color.muted,
    }
}

/// Ligne d'un canal : icône, nom, pastilles de mention et de non-lus,
/// nombre de participants et lien vers le chat d'un canal vocal (F180).
/// Le salon vocal où l'on est est mis en avant sur le fond doux de
/// l'accent.
fn channel_row(channel: &ChannelItem, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let chat = (channel.kind == ChannelKindView::Voice).then(|| {
        link(
            SharedString::from(format!("chat-{}", channel.id)),
            ChatText::ChatLink.text(ctx.lang),
            ctx.intents.on_click_here(Intent::SelectChannel(channel.id)),
            t,
        )
    });
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("channel-{}", channel.id)))
        .flex()
        .items_center()
        .gap(t.space.lg)
        .px(t.space.lg)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .text_size(t.text.lg)
        .text_color(channel_color(channel, t))
        .hover(move |style| style.bg(hover))
        .when(channel.selected, |row| row.bg(t.color.selected))
        .when(channel.in_voice, |row| {
            row.bg(t.color.accent_soft).font_weight(t.weight.semibold)
        })
        .child(channel_mark(channel, t))
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(channel.name.clone())),
        )
        .children(
            channel
                .mentions
                .as_deref()
                .map(|count| mention_pill(count, t)),
        )
        .children(channel.unread.as_deref().map(|count| unread_pill(count, t)))
        .children(channel.count.clone().map(|count| caption(count, t)))
        .children(chat)
        .on_click(ctx.intents.on_click(channel.action.clone()))
}

/// Signe du canal (« # » ou note), discret, en encre d'accent dans le
/// vocal où l'on est.
fn channel_mark(channel: &ChannelItem, t: &Theme) -> Div {
    let icon = match channel.kind {
        ChannelKindView::Text => "#",
        ChannelKindView::Voice => "\u{266a}",
    };
    let color = if channel.in_voice {
        t.color.accent_ink
    } else {
        t.color.faint
    };
    div()
        .w(t.size.channel_mark)
        .text_color(color)
        .font_weight(t.weight.medium)
        .child(icon)
}
