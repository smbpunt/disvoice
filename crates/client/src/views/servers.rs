//! Onglet « Vos serveurs » (F164), en attendant le rangement de T50 : une
//! liste simple de tous les serveurs ajoutés, connectés ou non, avec leurs
//! initiales (F160), leur état, leurs non-lus (F35) et mentions (F115) ;
//! un clic ouvre le serveur (F165). « Ajouter un serveur » ouvre l'ajout
//! (F01).

use disvoice_client_core::app::{AppView, Intent, ServerItem};
use disvoice_client_core::i18n::ServersLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::widgets::{
    ButtonKind, badge_color, button, caption, card_surface, heading, mention_pill, monogram_tile,
    panel, status_dot, unread_pill,
};

/// Page de l'onglet, centrée et défilante.
pub(crate) fn render(view: &AppView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let column = div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .w_full()
        .max_w(t.size.page)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mb(t.space.md)
                .child(heading(ServersLabel::YourServers.text(ctx.lang), t))
                .child(button(
                    "servers-add",
                    ServersLabel::AddServer.text(ctx.lang),
                    ButtonKind::Primary,
                    Some(ctx.intents.on_click(Intent::OpenAddServer)),
                    t,
                )),
        )
        .children(view.servers.iter().map(|server| row(server, ctx)));
    panel(t).flex().flex_1().min_w_0().h_full().child(
        div()
            .id("servers-page")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .p(t.space.x5l)
            .overflow_y_scroll()
            .child(column),
    )
}

/// Ligne d'un serveur ; un clic l'ouvre.
fn row(server: &ServerItem, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.border_strong;
    card_surface(t)
        .id(SharedString::from(format!("servers-row-{}", server.id)))
        .flex()
        .items_center()
        .gap(t.space.xl)
        .p(t.space.xl)
        .cursor_pointer()
        .hover(move |style| style.border_color(hover))
        .child(monogram_tile(&server.monogram, t))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(t.weight.semibold)
                        .text_color(t.color.text)
                        .truncate()
                        .child(SharedString::from(server.name.clone())),
                )
                .child(caption(server.status.clone(), t).truncate()),
        )
        .children(
            server
                .mentions
                .as_deref()
                .map(|count| mention_pill(count, t)),
        )
        .children(server.unread.as_deref().map(|count| unread_pill(count, t)))
        .child(status_dot(badge_color(server.badge, t), t))
        .on_click(ctx.intents.on_click(Intent::SelectServer(server.id)))
}
