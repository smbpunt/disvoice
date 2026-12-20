//! Server card (F174): initials, name, unread and mentions (or
//! "À jour", or the state), voice badge and star (F175). A click
//! opens the server; the card can be dragged (F178) and, dropped on another,
//! tells the model, which decides the arrangement.

use disvoice_client_core::ServerId;
use disvoice_client_core::app::{
    ConnectionBadge, DropTarget, Intent, LibraryCard, LibraryIntent, Monogram, PhotoKey, Section,
};
use disvoice_client_core::i18n::LibraryLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Div, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, svg,
};

use super::super::Ctx;
use super::super::attachments::PictureCache;
use super::super::widgets::{
    Face, badge_color, card_surface, clickable_card, server_tile, status_dot, tile_size,
};
use crate::icons;
use crate::theme;
use crate::tooltip::Tooltip;

/// Card being dragged: what the mouse carries, and its preview.
#[derive(Clone)]
pub(super) struct DraggedCard {
    pub(super) server: ServerId,
    name: String,
    monogram: Monogram,
    photo: Option<PhotoKey>,
    pictures: Entity<PictureCache>,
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
            .child(server_tile(
                Face::new(&self.monogram, self.photo.as_ref()),
                tile_size(&t),
                &self.pictures,
                &t,
            ))
            .child(
                div()
                    .truncate()
                    .font_weight(t.weight.semibold)
                    .text_color(t.color.text)
                    .child(SharedString::from(self.name.clone())),
            )
    }
}

/// Card shown in `section`.
pub(super) fn render(card: &LibraryCard, section: Section, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let accent = t.color.accent;
    let dragged = DraggedCard {
        server: card.server,
        name: card.name.clone(),
        monogram: card.monogram.clone(),
        photo: card.photo.clone(),
        pictures: ctx.pictures.clone(),
    };
    let server = card.server;
    let id = SharedString::from(format!("library-{section:?}-{server}"));
    let surface = clickable_card(id, t)
        .flex()
        .items_center()
        .gap(t.space.xl)
        .p(t.space.xl)
        .w(t.size.library_card)
        // Under the card, the panel of its section is not hovered: it does not
        // take the drop border at the same time as it.
        .block_mouse_except_scroll()
        .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
    // "Favoris" is not a drop target (F178).
    surface
        .when(section != Section::Favorites, |surface| {
            drop_target(surface, server, section, accent, ctx)
        })
        .on_click(ctx.intents.on_click(Intent::SelectServer(server)))
        .child(server_tile(
            Face::new(&card.monogram, card.photo.as_ref()),
            tile_size(t),
            ctx.pictures,
            t,
        ))
        .child(text(card, ctx))
        // Offline or connecting, the status badge is added to the
        // line that says so.
        .children(
            (card.badge != ConnectionBadge::Online)
                .then(|| status_dot(badge_color(card.badge, t), t)),
        )
        .children(card.in_voice.as_ref().map(|count| voice_pill(count, ctx)))
        .child(star(card, section, ctx))
}

/// Card onto which another card is dropped; the one being dragged does not light up
/// on itself.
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

/// Name, and the unread line highlighted if there is a mention.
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

/// "{n} en vocal" badge.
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

/// Star: adds to or removes from favorites, without opening the server.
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
