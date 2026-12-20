//! Calm home (F171): "Tout est calme", busy voice channels as
//! large cards ("En direct"), the other servers as badges.

use disvoice_client_core::app::{
    CalmHomeView, HomeView, Intent, LiveRoomView, ParticipantView, ServerChipView,
};
use disvoice_client_core::i18n::{VoiceLabel, WelcomeLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::home::{dot_mark, greeting};
use super::widgets::{
    AvatarSize, ButtonKind, Face, avatar, button, caption, card_surface, clickable_card, heading,
    link, server_tile, speaking_ring, tile_size, unread_pill,
};
use crate::tooltip::Tooltip;

/// Calm home: greeting, "En direct", then the other servers.
pub(crate) fn render(home: &HomeView, calm: &CalmHomeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let header = greeting(
        home,
        calm.title.clone(),
        calm.talking.clone().into(),
        t.color.online,
        ctx,
    )
    .child(
        div()
            .text_size(t.text.xl)
            .text_color(t.color.secondary)
            .child(SharedString::from(calm.reading.clone())),
    );
    div()
        .child(header)
        .children(live(&calm.live, ctx))
        .child(others(calm, ctx))
}

/// "En direct", if there is a busy voice channel.
fn live(rooms: &[LiveRoomView], ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    if rooms.is_empty() {
        return None;
    }
    let title = div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(dot_mark(t.color.accent, t))
        .child(heading(WelcomeLabel::Live.text(ctx.lang), t));
    Some(
        div().flex().flex_col().gap(t.space.x2l).child(title).child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.x3l)
                .children(rooms.iter().map(|room| live_room(room, ctx))),
        ),
    )
}

/// Card of a channel: channel and server, avatars, names, "Rejoindre
/// l'appel" (or "Revenir à l'appel") and "Ouvrir le serveur".
fn live_room(room: &LiveRoomView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    card_surface(t)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(t.size.live_card)
        .gap(t.space.x3l)
        .p(t.space.x4l)
        .child(room_title(room, ctx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.x2l)
                .child(
                    div()
                        .flex()
                        .gap(t.space.xs)
                        .children(room.faces.iter().map(|face| face_button(room, face, ctx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(t.text.lg)
                        .text_color(t.color.body)
                        .child(SharedString::from(room.names.clone())),
                ),
        )
        .child(room_actions(room, ctx))
}

/// Initials of the server, name of the channel and of the server.
fn room_title(room: &LiveRoomView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&room.monogram, room.photo.as_ref());
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(server_tile(face, tile_size(t), ctx.pictures, t))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.xl)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(room.room.clone())),
                )
                .child(caption(room.server_name.clone(), t)),
        )
}

/// "Rejoindre l'appel" ("Revenir à l'appel" if I am in it) and "Ouvrir
/// le serveur".
fn room_actions(room: &LiveRoomView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let lang = ctx.lang;
    let join = if room.joined {
        VoiceLabel::BackToCall.text(lang)
    } else {
        WelcomeLabel::JoinCall.text(lang)
    };
    let id = |what: &str| {
        SharedString::from(format!("home-live-{what}-{}-{}", room.server, room.channel))
    };
    let join_intent = Intent::JoinFromHome(room.server, room.channel);
    div()
        .flex()
        .flex_wrap()
        .gap(t.space.lg)
        .child(
            button(
                id("join"),
                join,
                ButtonKind::Primary,
                Some(ctx.intents.on_click(join_intent)),
                t,
            )
            .flex_1(),
        )
        .child(button(
            id("open"),
            WelcomeLabel::OpenServer.text(lang),
            ButtonKind::Secondary,
            Some(ctx.intents.on_click(Intent::SelectServer(room.server))),
            t,
        ))
}

/// Avatar of a participant; a click opens their card (F308).
fn face_button(room: &LiveRoomView, face: &ParticipantView, ctx: &Ctx) -> impl IntoElement {
    let id = format!("home-face-{}-{}-{}", room.server, room.channel, face.user);
    div()
        .id(SharedString::from(id))
        .cursor_pointer()
        .child(ringed(face, ctx))
        .tooltip(Tooltip::text(VoiceLabel::UserCard.text(ctx.lang)))
        .on_click(ctx.intents.on_open_card(face.card))
}

/// Avatar of a participant, ringed with the accent when speaking (F25).
fn ringed(participant: &ParticipantView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let face = Face::new(&participant.monogram, participant.photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_lg, t.text.xl);
    let picture = avatar(face, size, ctx.pictures, t);
    speaking_ring(participant.speaking, t.size.border_thick, picture, t)
}

/// "Ailleurs, tout est à jour" if there are badges, the other
/// servers as badges, and "Voir tous vos serveurs".
fn others(calm: &CalmHomeView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.x2l)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(t.space.xl)
                .children(calm.elsewhere.clone().map(|title| heading(title, t)))
                .child(link(
                    "home-see-all-servers",
                    WelcomeLabel::SeeAllServers.text(ctx.lang),
                    ctx.intents.on_click(Intent::OpenServers),
                    t,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.lg)
                .children(calm.others.iter().map(|chip| server_chip(chip, ctx))),
        )
}

/// Badge of a server: initials, name, unread; a click opens it.
fn server_chip(chip: &ServerChipView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let tile = server_tile(
        Face::new(&chip.monogram, chip.photo.as_ref()),
        AvatarSize::new(t.size.avatar_md, t.text.caption),
        ctx.pictures,
        t,
    );
    clickable_card(SharedString::from(format!("home-chip-{}", chip.server)), t)
        .flex()
        .items_center()
        .gap(t.space.lg)
        .py(t.space.sm)
        .pl(t.space.sm)
        .pr(t.space.xl)
        .rounded(t.radius.card)
        .child(tile)
        .child(
            div()
                .text_size(t.text.md)
                .font_weight(t.weight.medium)
                .text_color(t.color.text)
                .child(SharedString::from(chip.name.clone())),
        )
        .children(chip.unread.as_deref().map(|count| unread_pill(count, t)))
        .on_click(ctx.intents.on_click(Intent::OpenHomeCard(chip.server)))
}
