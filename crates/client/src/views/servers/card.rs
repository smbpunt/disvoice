//! Carte d'un serveur (F174) : initiales, nom, non-lus et mentions (ou
//! « À jour », ou l'état), pastille du vocal et étoile (F175). Un clic
//! ouvre le serveur ; la carte se glisse (F178) et, déposée sur une autre,
//! le dit au modèle, qui décide du rangement.

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    ConnectionBadge, DropTarget, Intent, LibraryCard, LibraryIntent, Monogram, Section,
};
use disvoice_client_core::i18n::LibraryLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, svg,
};

use super::super::Ctx;
use super::super::widgets::{badge_color, card_surface, monogram_tile, status_dot};
use crate::icons;
use crate::theme;
use crate::tooltip::Tooltip;

/// Carte en cours de glisser : ce que porte la souris, et son aperçu.
#[derive(Clone)]
pub(super) struct DraggedCard {
    pub(super) server: ServerId,
    name: String,
    monogram: Monogram,
}

impl Render for DraggedCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        card_surface(&t)
            .flex()
            .items_center()
            .gap(t.space.xl)
            .p(t.space.xl)
            .w(t.size.library_card)
            .font_family(t.font.ui)
            .opacity(t.opacity.hover)
            .child(monogram_tile(&self.monogram, &t))
            .child(
                div()
                    .truncate()
                    .font_weight(t.weight.semibold)
                    .text_color(t.color.text)
                    .child(SharedString::from(self.name.clone())),
            )
    }
}

/// Carte montrée dans `section`.
pub(super) fn render(card: &LibraryCard, section: Section, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let (hover, accent) = (t.color.border_strong, t.color.accent);
    let dragged = DraggedCard {
        server: card.server,
        name: card.name.clone(),
        monogram: card.monogram.clone(),
    };
    let server = card.server;
    let surface = card_surface(t)
        .id(SharedString::from(format!("library-{section:?}-{server}")))
        .flex()
        .items_center()
        .gap(t.space.xl)
        .p(t.space.xl)
        .w(t.size.library_card)
        .cursor_pointer()
        .hover(move |style| style.border_color(hover))
        // Sous la carte, le panneau de sa section n'est pas survolé : il ne
        // prend pas la bordure d'un dépôt en même temps qu'elle.
        .block_mouse_except_scroll()
        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
    // « Favoris » n'est pas une cible de dépôt (F178).
    surface
        .when(section != Section::Favorites, |surface| {
            drop_target(surface, server, section, accent, ctx)
        })
        .on_click(ctx.intents.on_click(Intent::SelectServer(server)))
        .child(monogram_tile(&card.monogram, t))
        .child(text(card, ctx))
        // Hors ligne ou en connexion, la pastille d'état s'ajoute à la
        // ligne qui le dit.
        .children(
            (card.badge != ConnectionBadge::Online)
                .then(|| status_dot(badge_color(card.badge, t), t)),
        )
        .children(card.in_voice.as_ref().map(|count| voice_pill(count, ctx)))
        .child(star(card, section, ctx))
}

/// Carte où l'on dépose une autre carte ; celle qu'on glisse ne s'éclaire
/// pas sur elle-même.
fn drop_target(
    surface: Stateful<Div>,
    server: ServerId,
    section: Section,
    accent: Hsla,
    ctx: &Ctx,
) -> Stateful<Div> {
    let intents = ctx.intents.clone();
    let target = DropTarget::Card(server, section);
    surface
        .drag_over::<DraggedCard>(move |style, dragged, _, _| {
            if dragged.server == server {
                style
            } else {
                style.border_color(accent)
            }
        })
        .on_drop(move |dragged: &DraggedCard, _, _| {
            intents.send(Intent::Library(LibraryIntent::Drop(dragged.server, target)));
        })
}

/// Nom, et la ligne des non-lus mise en avant s'il y a une mention.
fn text(card: &LibraryCard, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let meta = if card.mentioned {
        t.color.accent_text
    } else {
        t.color.muted
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .font_weight(t.weight.semibold)
                .text_color(t.color.text)
                .child(SharedString::from(card.name.clone())),
        )
        .child(
            div()
                .truncate()
                .text_size(t.text.sm)
                .text_color(meta)
                .child(SharedString::from(card.meta.clone())),
        )
}

/// Pastille « {n} en vocal ».
fn voice_pill(count: &str, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .h(t.size.pill)
        .rounded_full()
        .bg(t.color.accent_soft)
        .text_color(t.color.accent_ink)
        .text_size(t.text.xs)
        .font_weight(t.weight.semibold)
        .child(div().size(t.space.sm).rounded_full().bg(t.color.accent))
        .child(SharedString::from(count.to_owned()))
}

/// Étoile : ajoute aux favoris ou en retire, sans ouvrir le serveur.
fn star(card: &LibraryCard, section: Section, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let (icon, ink, label) = if card.favorite {
        (
            icons::STAR_FILLED,
            t.color.accent,
            LibraryLabel::RemoveFavorite,
        )
    } else {
        (icons::STAR, t.color.faint, LibraryLabel::AddFavorite)
    };
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!(
            "library-star-{section:?}-{}",
            card.server
        )))
        .flex_none()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .tooltip(Tooltip::text(label.text(ctx.lang)))
        .on_click(
            ctx.intents
                .on_click_here(Intent::Library(LibraryIntent::ToggleFavorite(card.server))),
        )
        .child(svg().path(icon).size(t.size.icon).text_color(ink))
}
