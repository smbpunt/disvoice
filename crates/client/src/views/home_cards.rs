//! Ordinary home: "Vos serveurs" and its cards (F169), "On parle
//! de vous" (F170).

use disvoice_client_core::app::{
    BusyHomeView, CardVoiceView, HomeCardView, Intent, MentionEntryView,
};
use disvoice_client_core::i18n::{ServersLabel, WelcomeLabel};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::pins::excerpt;
use super::widgets::{
    AvatarSize, ButtonKind, Face, avatar, button, caption, clickable_card, heading, link,
    mention_pill, server_tile, tile_size,
};

/// "Vos serveurs": title, links and cards of the active servers.
pub(crate) fn servers(cards: &[HomeCardView], ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let lang = ctx.lang;
    let actions = div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(link(
            "home-see-all",
            WelcomeLabel::SeeAllAndSort.text(lang),
            ctx.intents.on_click(Intent::OpenServers),
            t,
        ))
        .child(button(
            "home-add-server",
            ServersLabel::AddServer.text(lang),
            ButtonKind::Primary,
            Some(ctx.intents.on_click(Intent::OpenAddServer)),
            t,
        ));
    div()
        .flex()
        .flex_col()
        .flex_grow()
        .min_w(t.size.home_card)
        .gap(t.space.x2l)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(t.space.xl)
                .child(heading(ServersLabel::YourServers.text(lang), t))
                .child(actions),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.x2l)
                .children(cards.iter().map(|card| server_card(card, ctx))),
        )
}

/// Card of an active server; a click opens it on its most active channel
/// (F153, F169).
fn server_card(card: &HomeCardView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    clickable_card(SharedString::from(format!("home-card-{}", card.server)), t)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(t.size.home_card)
        .gap(t.space.x2l)
        .p(t.space.x3l)
        .child(card_header(card, ctx))
        .child(
            div()
                .text_size(t.text.md)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(card.unread.clone())),
        )
        .children(
            card.voice
                .as_ref()
                .map(|voice| card_voice(card, voice, ctx)),
        )
        .on_click(ctx.intents.on_click(Intent::OpenHomeCard(card.server)))
}

/// Initials, name, "{n} en ligne" and mentions badge.
fn card_header(card: &HomeCardView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&card.monogram, card.photo.as_ref());
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(server_tile(face, tile_size(t), ctx.pictures, t))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.lg)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(card.name.clone())),
                )
                .child(caption(card.online.clone(), t)),
        )
        .children(card.mentions.as_deref().map(|count| mention_pill(count, t)))
}

/// "{salon} · {n} en vocal" and "Rejoindre", which joins this channel
/// without going through the click of the card.
fn card_voice(card: &HomeCardView, voice: &CardVoiceView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let join = Intent::JoinFromHome(card.server, voice.channel);
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .px(t.space.xl)
        .py(t.space.lg)
        .rounded(t.radius.xl)
        .bg(t.color.accent_soft)
        .text_color(t.color.accent_ink)
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .child(
            div()
                .flex_1()
                .truncate()
                .child(SharedString::from(voice.text.clone())),
        )
        .child(
            div()
                .id(SharedString::from(format!("home-join-{}", card.server)))
                .underline()
                .cursor_pointer()
                .child(WelcomeLabel::Join.text(ctx.lang))
                .on_click(ctx.intents.on_click_here(join)),
        )
}

/// "On parle de vous", if there are mentions (F170).
pub(crate) fn mentions(busy: &BusyHomeView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if busy.mentions.is_empty() {
        return None;
    }
    let more = busy.more_mentions.as_ref().map(|text| {
        button(
            "home-more-mentions",
            text.clone(),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::ShowAllMentions)),
            t,
        )
    });
    Some(
        div()
            .flex()
            .flex_col()
            .flex_grow()
            .w(t.size.mention_column)
            .gap(t.space.x2l)
            .child(heading(WelcomeLabel::AboutYou.text(ctx.lang), t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(t.space.lg)
                    .children(busy.mentions.iter().map(|entry| mention(entry, ctx)))
                    .children(more),
            ),
    )
}

/// Author of the mention if known, which opens their card (F308),
/// channel and server, time.
fn mention_heading(entry: &MentionEntryView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_wrap()
        .gap(t.space.md)
        .children(entry.message.as_ref().map(|message| {
            let id = format!("home-mention-author-{}-{}", entry.server, entry.channel);
            caption(message.author.clone(), t)
                .id(SharedString::from(id))
                .cursor_pointer()
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .hover(|style| style.underline())
                .on_click(ctx.intents.on_open_card(message.author_card))
        }))
        .child(caption(entry.place.clone(), t))
        .children(
            entry
                .message
                .as_ref()
                .map(|message| caption(message.time.clone(), t)),
        )
}

/// Entry of a channel: where, how many and, if known, the latest
/// mention; a click opens the channel.
fn mention(entry: &MentionEntryView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let id = format!("home-mention-{}-{}", entry.server, entry.channel);
    clickable_card(SharedString::from(id), t)
        .flex()
        .gap(t.space.xl)
        .p(t.space.x2l)
        .child(mention_avatar(entry, ctx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(t.space.xs)
                .child(mention_heading(entry, ctx))
                .children(entry.message.as_ref().map(|message| {
                    div()
                        .text_size(t.text.md)
                        .text_color(t.color.body)
                        .line_clamp(t.size.mention_lines)
                        .child(excerpt(&message.text, t))
                })),
        )
        .child(mention_pill(&entry.count, t))
        .on_click(
            ctx.intents
                .on_click(Intent::OpenHomeChannel(entry.server, entry.channel)),
        )
}

/// Avatar of the entry: its author, whose card it opens (F308), when the
/// message is known, otherwise the tile of the server.
fn mention_avatar(entry: &MentionEntryView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let face = Face::new(&entry.monogram, entry.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.sm);
    match &entry.message {
        Some(message) => {
            let id = format!("home-mention-face-{}-{}", entry.server, entry.channel);
            avatar(face, size, ctx.pictures, t)
                .id(SharedString::from(id))
                .cursor_pointer()
                .on_click(ctx.intents.on_open_card(message.author_card))
                .into_any_element()
        }
        None => server_tile(face, size, ctx.pictures, t).into_any_element(),
    }
}
