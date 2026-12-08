//! Barre latérale des serveurs, à la Discord (F05) : icône « Accueil » en
//! haut, séparée des serveurs par un trait (F150), puis pour chaque serveur
//! sa tuile d'initiales (F160), sa pastille d'état, ses non-lus (F35) et
//! ses mentions à part (F115), et le bouton d'ajout (F01).

use disvoice_client_core::app::{AppView, Intent, MainView, ServerItem};
use disvoice_client_core::i18n::ServersLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::widgets::{badge_color, mention_pill, monogram_tile, status_dot, unread_pill};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Colonne des serveurs.
pub(crate) fn render(view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .id("servers")
        .flex()
        .flex_col()
        .items_center()
        .gap(t.space.md)
        .py(t.space.xs)
        .w(t.size.servers_column)
        .h_full()
        .flex_shrink_0()
        .overflow_y_scroll()
        .child(home_button(view, ctx))
        .child(
            div()
                .w(t.size.separator)
                .h(t.size.border_thick)
                .rounded_full()
                .bg(t.color.border_strong),
        )
        .children(view.servers.iter().map(|server| server_icon(server, ctx)))
        .child(add_button(ctx))
}

/// Case carrée d'une tuile de la barre, entourée d'un anneau d'accent quand
/// elle est affichée.
fn slot(id: impl Into<gpui::ElementId>, shown: bool, t: &Theme) -> Stateful<Div> {
    let ring = t.color.accent;
    div()
        .id(id.into())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(t.space.hair)
        .rounded(t.radius.card)
        .border(t.size.border_thick)
        .border_color(if shown { ring } else { t.color.transparent })
        .cursor_pointer()
        .hover(move |style| style.border_color(ring))
}

fn server_icon(server: &ServerItem, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let tooltip = format!("{} — {}", server.name, server.status);
    let corner = t.size.badge_offset;
    slot(
        SharedString::from(format!("server-{}", server.id)),
        server.selected,
        t,
    )
    .child(monogram_tile(&server.monogram, t))
    .child(
        status_dot(badge_color(server.badge, t), t)
            .absolute()
            .top(corner)
            .right(corner),
    )
    .children(server.unread.as_deref().map(|count| {
        unread_pill(count, t)
            .absolute()
            .bottom(corner)
            .right(corner)
    }))
    .children(server.mentions.as_deref().map(|count| {
        mention_pill(count, t)
            .absolute()
            .bottom(corner)
            .left(corner)
    }))
    .tooltip(Tooltip::text(tooltip))
    .on_click(ctx.intents.on_click(Intent::SelectServer(server.id)))
}

/// Icône « Accueil » (F150), mise en avant comme un serveur affiché quand
/// l'accueil est à l'écran.
fn home_button(view: &AppView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let shown = match view.main {
        MainView::Empty | MainView::Home(_) => true,
        MainView::Offline(_) | MainView::Server(_) => false,
    };
    slot("home", shown, t)
        .child(
            square(t)
                .when(shown, |square| square.bg(t.color.solid))
                .child(
                    svg()
                        .path(icons::HOUSE)
                        .size(t.size.icon_lg)
                        .text_color(if shown {
                            t.color.on_solid
                        } else {
                            t.color.text
                        }),
                ),
        )
        .tooltip(Tooltip::text(ServersLabel::Home.text(ctx.lang)))
        .on_click(ctx.intents.on_click(Intent::OpenHome))
}

/// Carré de la taille d'une tuile, sur un fond de champ.
fn square(t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(t.size.tile)
        .rounded(t.radius.xl)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
}

fn add_button(ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    slot("add-server", false, t)
        .child(
            square(t)
                .text_color(t.color.text)
                .text_size(t.text.title)
                .child("+"),
        )
        .tooltip(Tooltip::text(ServersLabel::AddServer.text(ctx.lang)))
        .on_click(ctx.intents.on_click(Intent::OpenAddServer))
}
