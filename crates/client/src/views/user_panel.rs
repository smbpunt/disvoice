//! Panneau en bas de la colonne des canaux : mon avatar, mon pseudo, mon
//! rôle et « En vocal · {salon} » sur le serveur affiché (F180), micro et
//! casque en icônes (F21, F139), réglables ici hors appel, et l'engrenage
//! de la page de réglages (F61). Le vocal et le partage d'écran sont dans
//! la barre d'appel (F166, F182).

use disvoice_client_core::app::{AppView, ServerView};
use gpui::{Div, IntoElement, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{mute_buttons, small_settings_gear};
use super::widgets::{avatar, caption};

/// Panneau complet ; `server` est le serveur affiché, dont le pseudo et le
/// rôle sont montrés.
pub(crate) fn render(server: &ServerView, view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.md)
        .m(t.space.md)
        .p(t.space.lg)
        .rounded(t.radius.card)
        .border(t.size.border)
        .border_color(t.color.border)
        .bg(t.color.raised)
        .child(identity_row(server, view, ctx))
}

/// Avatar, pseudo, rôle et salon vocal sur le serveur affiché, boutons
/// micro et casque (F21, F139) quand `client-core` les y met (hors appel,
/// F180) : sinon, ils sont dans la barre d'appel.
fn identity_row(server: &ServerView, view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(avatar(
            &server.me_monogram,
            t.size.avatar_md,
            t.text.caption,
            t,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(t.text.md)
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(server.me.clone())),
                )
                .child(caption(server.role.clone(), t).truncate())
                .children(
                    server
                        .my_voice
                        .clone()
                        .map(|place| caption(place, t).text_color(t.color.online_text).truncate()),
                ),
        )
        .child(
            div()
                .flex()
                .gap(t.space.xs)
                .children(
                    server
                        .mute_in_panel
                        .then(|| mute_buttons("panel", &view.controls, ctx)),
                )
                .child(small_settings_gear("settings", ctx)),
        )
}
