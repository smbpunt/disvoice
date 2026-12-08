//! Accueil calme (F171) : « Tout est calme », salons vocaux occupés en
//! grandes cartes (« En direct »), les autres serveurs en pastilles.

use disvoice_client_core::app::{
    CalmHomeView, HomeView, Intent, LiveRoomView, ParticipantView, ServerChipView,
};
use disvoice_client_core::i18n::{VoiceLabel, WelcomeLabel};
use gpui::{
    Div, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div,
};

use super::Ctx;
use super::home::{dot_mark, greeting};
use super::widgets::{
    ButtonKind, avatar, button, caption, card_surface, clickable_card, heading, link,
    monogram_tile, unread_pill,
};
use crate::theme::Theme;

/// Accueil calme : bonjour, « En direct », puis les autres serveurs.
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

/// « En direct », s'il y a un salon vocal occupé.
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

/// Carte d'un salon : salon et serveur, avatars, noms, « Rejoindre
/// l'appel » (ou « Revenir à l'appel ») et « Ouvrir le serveur ».
fn live_room(room: &LiveRoomView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    card_surface(t)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(t.size.live_card)
        .gap(t.space.x3l)
        .p(t.space.x4l)
        .child(room_title(room, t))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.x2l)
                .child(
                    div()
                        .flex()
                        .gap(t.space.xs)
                        .children(room.faces.iter().map(|face| ringed(face, t))),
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

/// Initiales du serveur, nom du salon et du serveur.
fn room_title(room: &LiveRoomView, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(t.space.xl)
        .child(monogram_tile(&room.monogram, t))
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

/// « Rejoindre l'appel » (« Revenir à l'appel » si j'y suis) et « Ouvrir
/// le serveur ».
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

/// Avatar d'un participant, cerclé d'accent quand il parle (F25).
fn ringed(face: &ParticipantView, t: &Theme) -> Div {
    let ring = if face.speaking {
        t.color.accent
    } else {
        t.color.transparent
    };
    div()
        .flex_none()
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(ring)
        .child(avatar(&face.monogram, t.size.avatar_lg, t.text.xl, t))
}

/// « Ailleurs, tout est à jour » s'il y a des pastilles, les autres
/// serveurs en pastilles, et « Voir tous vos serveurs ».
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

/// Pastille d'un serveur : initiales, nom, non-lus ; un clic l'ouvre.
fn server_chip(chip: &ServerChipView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let tile = monogram_tile(&chip.monogram, t)
        .size(t.size.avatar_md)
        .text_size(t.text.caption);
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
