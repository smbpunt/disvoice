//! Channels column (F180): "← Accueil" (F165), the server (initials,
//! name, "{n} en ligne") and its menu (F65, including copying the invitation
//! link F104), channels by category (F10, F11), participants of
//! voice channels and their count, who is speaking (F12, F25), their
//! microphone/headset state and the mute by an admin as icons (F109, F140), unread
//! per channel (F35) and mentions apart (F115), screen shares in progress
//! (F120, F124), my direct messages under them (F323), the « Notifications »
//! menu of the server or of a place right clicked and the crossed bell of
//! a place set to « Rien » (F342, F343), and at the bottom the user panel.

use disvoice_client_core::app::{
    AppView, ChannelGroup, ChannelItem, ChannelKindView, Intent, OwnShare, ServerMenuItem,
    ServerView, ShareIntent, ShareItemView, VideoIntent,
};
use disvoice_client_core::i18n::{ChatText, ServersLabel, ShareLabel, ViewerLabel};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClipboardItem, Div, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::{chip, danger_chip};
use super::widgets::{
    Face, caption, floating_menu, link, mention_pill, panel, raised, section_label, server_tile,
    tile_size, unread_pill,
};
use super::{Ctx, notifications, participants, top_bar, user_panel};
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Channels column of a synced server.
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
                .children(server.groups.iter().map(|group| group_view(group, ctx)))
                .children(
                    server
                        .direct
                        .as_ref()
                        .map(|direct| super::direct::section(direct, ctx)),
                ),
        )
        .child(user_panel::render(server, view, ctx))
        .children(
            server
                .menu
                .as_deref()
                .map(|items| floating_menu(server_menu(items, server, ctx))),
        )
        .children(
            server
                .level_menu
                .as_ref()
                .map(|menu| floating_menu(notifications::level_menu(menu, ctx))),
        )
}

/// The server: its initials, its name which opens or closes its menu,
/// "{n} en ligne" (F180). "Retirer ce serveur" is in the menu (R4).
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
        .child(server_tile(
            Face::new(&server.monogram, server.photo.as_ref()),
            tile_size(t),
            ctx.pictures,
            t,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(menu_toggle(server, ctx))
                .child(caption(server.online.clone(), t).truncate()),
        )
}

/// Name of the server, which opens or closes its menu (F65).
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

/// Menu open under the server name, over the channel list:
/// its entries depend on the role (F65), "Retirer ce serveur" for everyone
/// (R4). "Copier le lien d'invitation" writes the server link to the
/// clipboard before passing the action along.
fn server_menu(items: &[ServerMenuItem], server: &ServerView, ctx: &Ctx) -> Div {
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
                ServerMenuItem::CopyInvite => server.invite.clone(),
                ServerMenuItem::Administration
                | ServerMenuItem::ServerPhoto
                | ServerMenuItem::AdminToken
                | ServerMenuItem::Notifications
                | ServerMenuItem::Remove => None,
            };
            let intent = item.intent(server.id);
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
                    intents.send(intent.clone());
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

/// Channel, then the participants of a voice channel.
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
        .children(watch_all(channel, ctx))
}

/// "Tout regarder" (F461), under the shares of a channel that has several.
fn watch_all(channel: &ChannelItem, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let intent = channel.watch_all.clone()?;
    let button = chip(
        SharedString::from(format!("watch-all-{}", channel.id)),
        ViewerLabel::WatchAll.text(ctx.lang),
        false,
        Some(ctx.intents.on_click_here(intent)),
        t,
    );
    let row = div().flex().justify_end().pl(t.size.indent);
    Some(row.py(t.space.hair).child(button))
}

/// Share in progress in this channel (F120): "Regarder", "Arrêter" for
/// an admin (F124), "sans son" (F122).
fn share_row(share: &ShareItemView, ctx: &Ctx) -> Div {
    let row = share_line(share, ctx);
    div()
        .flex()
        .flex_col()
        .child(row)
        .children(watchers_row(share, ctx))
}

fn share_line(share: &ShareItemView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = |what: &str| SharedString::from(format!("share-{what}-{}", share.video.user));
    let action = |intent| ctx.intents.on_click_here(intent);
    let watch = share.watch_button().map(|intent| {
        let label = if share.watching {
            ViewerLabel::StopWatching
        } else {
            ViewerLabel::Watch
        };
        let on_click = Some(action(Intent::Video(intent)));
        let label = label.text(ctx.lang);
        chip(id("watch"), label, share.watching, on_click, t)
    });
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
        .children(watch)
        .children(share.own.map(|own| own_chip(own, ctx)))
        .when(share.can_stop, |row| {
            row.child(danger_chip(
                id("stop"),
                ShareLabel::Stop.text(ctx.lang),
                action(Intent::Share(ShareIntent::StopOther(share.video.user))),
                t,
            ))
        })
}

/// Hides my own share in the call, or shows it again: for me alone (F459).
fn own_chip(own: OwnShare, ctx: &Ctx) -> impl IntoElement + use<> {
    let label = match own {
        OwnShare::Shown => ViewerLabel::HideOwn,
        OwnShare::Hidden => ViewerLabel::ShowOwn,
    };
    let toggle = Intent::Video(VideoIntent::ToggleOwnShare);
    let on_click = Some(ctx.intents.on_click_here(toggle));
    chip(
        "share-own",
        label.text(ctx.lang),
        false,
        on_click,
        ctx.theme,
    )
}

/// Who watches it, for the one who shares and the admins (F460).
fn watchers_row(share: &ShareItemView, ctx: &Ctx) -> Option<impl IntoElement + use<>> {
    let t = ctx.theme;
    let text = share.watchers.clone()?;
    let id = SharedString::from(format!("share-watchers-{}", share.video.user));
    let row = caption(text.clone(), t)
        .id(id)
        .pl(t.size.indent)
        .truncate()
        .tooltip(Tooltip::text(text));
    Some(row)
}

/// Name color: accent ink in the voice channel one is in, full if
/// there is something new or if it is displayed, muted otherwise.
fn channel_color(channel: &ChannelItem, t: &Theme) -> Hsla {
    let strong = channel.selected || channel.unread.is_some() || channel.mentions.is_some();
    match (channel.in_voice, strong) {
        (true, _) => t.color.accent_ink,
        (false, true) => t.color.text,
        (false, false) => t.color.muted,
    }
}

/// Channel row: icon, name, crossed bell, mention and unread badges,
/// participant count and link to the chat of a voice channel (F180,
/// F343); a right click opens its « Notifications » menu (F342). The
/// voice channel one is in is highlighted on the soft background of the
/// accent.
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
        .when(channel.muted, |row| {
            row.child(notifications::muted_mark(ctx))
        })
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
        .on_mouse_down(
            MouseButton::Right,
            ctx.intents.on_right_click(channel.level_menu.clone()),
        )
}

/// Sign of the channel ("#" or note), discreet, in accent ink in the
/// voice channel one is in.
fn channel_mark(channel: &ChannelItem, t: &Theme) -> Div {
    let icon = super::widgets::channel_sign(channel.kind);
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
