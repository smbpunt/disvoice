//! Navigation (F164, F165) : la barre du haut, hors d'un serveur (logo et
//! « disvoice », onglets « Accueil » et « Vos serveurs », « Réglages » et
//! mon avatar, R2), et « ← Accueil », en haut d'un serveur. La recherche
//! et les notifications de la maquette n'existent pas.

use disvoice_client_core::app::{Intent, Monogram, NavTab};
use disvoice_client_core::i18n::{CommonLabel, ServersLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, svg,
};

use super::Ctx;
use super::controls::{settings_gear, tab, tab_bar};
use super::widgets::online_avatar;
use crate::icons;
use crate::tooltip::Tooltip;

/// Barre du haut, onglet `open` mis en avant, et `me`, mon avatar.
pub(crate) fn render(open: NavTab, me: Option<&Monogram>, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let lang = ctx.lang;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(t.space.x4l)
        .px(t.space.md)
        .child(logo(ctx))
        .child(
            tab_bar(t)
                .child(tab(
                    "tab-home",
                    ServersLabel::Home.text(lang),
                    open == NavTab::Home,
                    ctx.intents.on_click(Intent::OpenHome),
                    t,
                ))
                .child(tab(
                    "tab-servers",
                    ServersLabel::YourServers.text(lang),
                    open == NavTab::Servers,
                    ctx.intents.on_click(Intent::OpenServers),
                    t,
                )),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(t.space.md)
                .child(settings_gear("top-settings", ctx))
                .children(me.map(|monogram| my_avatar(monogram, ctx))),
        )
}

/// Mon avatar, après l'engrenage (R2) : initiales, teinte et pastille
/// verte ; sans action pour l'instant, ce que dit son infobulle.
fn my_avatar(monogram: &Monogram, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    online_avatar(monogram, t.size.square_button, t.text.lg, t)
        .id("top-me")
        .tooltip(Tooltip::text(CommonLabel::ProfileSoon.text(ctx.lang)))
}

/// Logo de l'application (F163) : les barres dans la couleur du texte, le
/// point dans celle de l'accent, puis « disvoice ».
fn logo(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let mark = div()
        .relative()
        .size(t.size.logo)
        .child(
            svg()
                .absolute()
                .size(t.size.logo)
                .path(icons::LOGO_BARS)
                .text_color(t.color.text),
        )
        .child(
            svg()
                .absolute()
                .size(t.size.logo)
                .path(icons::LOGO_DOT)
                .text_color(t.color.accent),
        );
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .child(mark)
        .child(
            div()
                .text_size(t.text.title)
                .font_weight(t.weight.semibold)
                .child(CommonLabel::AppName.text(ctx.lang)),
        )
}

/// « ← Accueil », en haut du panneau des salons ou de l'écran d'un
/// serveur hors ligne (F165).
pub(crate) fn back_home(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.text;
    div()
        .id("back-home")
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.xs)
        .px(t.space.x2l)
        .pt(t.space.md)
        .text_size(t.text.sm)
        .text_color(t.color.muted)
        .cursor_pointer()
        .hover(move |style| style.text_color(hover))
        .child(
            svg()
                .size(t.size.icon_sm)
                .path(icons::CHEVRON_LEFT)
                .text_color(t.color.muted),
        )
        .child(ServersLabel::Home.text(ctx.lang))
        .on_click(ctx.intents.on_click(Intent::OpenHome))
}
