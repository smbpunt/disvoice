//! Preview of a message's first link (F384 to F386), under its files and
//! above its reactions: a discreet card with a bar on its left, the name of
//! the site, the title in bold, the description on three lines at most and
//! the real domain in small (F418), its thumbnail on the right. Every text
//! is drawn as it is, plain (F415): no formatting, no link, no mention. A
//! click on the card or on its title sends the model's action, which asks
//! before opening (F387); the card itself opens nothing. For its author and
//! for an admin, a cross appears at its top right corner while it is
//! hovered (F394, F395); its click removes the preview at once and does not
//! reach the card. A video has a "Watch together" button (F518), whose click
//! does not reach the card either.
//!
//! The image of a direct link (F386) takes the place of the card, in the
//! box of the thread's images, drawn as an attached image (`attachments`).
//! Pictures come only from the window's picture cache, filled with the
//! bytes the model fetched from the server (F427); nothing is fetched here.

use std::collections::HashMap;

use disvoice_client_core::app::{
    CardThumbnailView, ChatView, LinkPreviewView, MessageId, PictureUse, PreviewCardView,
    PreviewRemoveView, WatchTogetherView,
};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement as _, ObjectFit, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, div, px,
};

use super::attachments::cache::{Source, SourceKind};
use super::attachments::{Part, cached, key, row};
use super::controls::chip;
use super::message::Painter;
use crate::tooltip::Tooltip;

/// Lines of a description at most (F384).
const DESCRIPTION_LINES: usize = 3;

/// The preview of message `id`, if something of it is drawn.
pub(crate) fn render(
    id: MessageId,
    preview: &LinkPreviewView,
    ctx: &Painter<'_>,
) -> Option<AnyElement> {
    match preview {
        LinkPreviewView::Card(card) => Some(card_view(id, card, ctx).into_any_element()),
        // Its own id: two messages may show the same picture (F392). The
        // flex row shrinks the hover box to the image, so the cross sits at
        // its corner and shows only over it.
        LinkPreviewView::Image(image) => Some(
            div()
                .id(SharedString::from(format!("link-image-{id}")))
                .flex()
                .pt(ctx.theme.space.xs)
                .child(
                    div()
                        .group(group(id))
                        .relative()
                        .child(row(std::slice::from_ref(&image.image), ctx))
                        .children(
                            image
                                .remove
                                .as_ref()
                                .map(|remove| remove_cross(id, remove, ctx)),
                        ),
                )
                .into_any_element(),
        ),
    }
}

/// The thumbnails of the cards of the thread, offered to the picture
/// cache; that of a direct link is offered with the attached images.
pub(crate) fn card_sources(chat: &ChatView, sources: &mut HashMap<SharedString, Source>) {
    let thumbnails = chat
        .messages
        .iter()
        .filter_map(|message| match &message.link_preview {
            Some(LinkPreviewView::Card(card)) => card.thumbnail.as_ref(),
            Some(LinkPreviewView::Image(_)) | None => None,
        });
    for thumbnail in thumbnails {
        if let Some(bytes) = &thumbnail.bytes {
            let source = Source {
                bytes: bytes.clone(),
                kind: SourceKind::Still(PictureUse::Thumbnail),
            };
            sources.insert(
                key(Part::Thumbnail, thumbnail.server, &thumbnail.picture),
                source,
            );
        }
    }
}

fn card_view(id: MessageId, card: &PreviewCardView, ctx: &Painter<'_>) -> impl gpui::IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("link-preview-{id}")))
        .group(group(id))
        .relative()
        .mt(t.space.sm)
        .w(t.pictures.card_width)
        .max_w_full()
        .flex()
        .items_start()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .border_l(t.size.border_thick)
        .border_color(t.color.border_strong)
        .bg(t.color.card)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(ctx.intents.on_click(card.open.clone()))
        .child(texts(id, card, ctx))
        .children(card.thumbnail.as_ref().map(|shown| thumbnail(shown, ctx)))
        .children(
            card.remove
                .as_ref()
                .map(|remove| remove_cross(id, remove, ctx)),
        )
}

/// Hover group of the preview of message `id`: its cross shows with it.
fn group(id: MessageId) -> SharedString {
    SharedString::from(format!("link-preview-group-{id}"))
}

/// The cross at the top right corner of the preview, shown while it is
/// hovered. Its click goes no further than the cross: it opens no warning.
fn remove_cross(
    id: MessageId,
    remove: &PreviewRemoveView,
    ctx: &Painter<'_>,
) -> impl gpui::IntoElement {
    let t = ctx.theme;
    let strong = t.color.text;
    div()
        .id(SharedString::from(format!("link-preview-remove-{id}")))
        .absolute()
        .top(t.space.xs)
        .right(t.space.xs)
        .px(t.space.xs)
        .rounded(t.radius.sm)
        .bg(t.color.card)
        .text_color(t.color.faint)
        .cursor_pointer()
        .hover(move |style| style.text_color(strong))
        .invisible()
        .group_hover(group(id), |style| style.visible())
        .child("\u{00d7}")
        .tooltip(Tooltip::text(remove.label.clone()))
        .on_click(ctx.intents.on_click_here(remove.intent.clone()))
}

/// Site, title, channel, description and domain, in a column.
fn texts(id: MessageId, card: &PreviewCardView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .children(
            card.site
                .as_deref()
                .map(|site| small(site, ctx).text_color(t.color.secondary)),
        )
        .child(
            div()
                .font_weight(t.weight.semibold)
                .text_color(t.color.accent_text)
                .hover(|style| style.underline())
                .whitespace_normal()
                .child(plain(&card.title)),
        )
        .children(card.author.as_deref().map(|author| small(author, ctx)))
        .children(card.description.as_deref().map(|description| {
            div()
                .text_size(t.text.sm)
                .text_color(t.color.body)
                .whitespace_normal()
                .line_clamp(DESCRIPTION_LINES)
                .child(plain(description))
        }))
        .child(small(&card.host, ctx).text_color(t.color.muted))
        .children(card.watch.as_ref().map(|view| watch(id, view, ctx)))
}

/// "Watch together" (F518), greyed with its reason in the tooltip. A click
/// goes no further than the button, even greyed: it opens no warning.
fn watch(id: MessageId, view: &WatchTogetherView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    let name = SharedString::from(format!("watch-together-{id}"));
    let on_click = view.action.as_ref().ok();
    let on_click = on_click.map(|intent| ctx.intents.on_click_here(intent.clone()));
    let button = chip(name, view.label.clone(), false, on_click, t);
    let button = match &view.action {
        Ok(_) => button,
        Err(why) => button
            .tooltip(Tooltip::text(why.clone()))
            .on_click(|_, _, cx| cx.stop_propagation()),
    };
    div().flex().pt(t.space.xs).child(button)
}

/// The thumbnail in the box its announced sides reserve: empty until it
/// arrives, so that its arrival moves nothing.
fn thumbnail(shown: &CardThumbnailView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    ctx.near.saw(shown.picture.clone());
    let picture = shown.bytes.as_ref().map(|_| {
        let key = key(Part::Thumbnail, shown.server, &shown.picture);
        cached(key, ctx.pictures, ObjectFit::Cover).with_fallback(|| gpui::Empty.into_any_element())
    });
    div()
        .w(px(shown.width as f32))
        .h(px(shown.height as f32))
        .flex_none()
        .overflow_hidden()
        .rounded(t.radius.sm)
        .children(picture)
}

/// A short line of the card, in small type, cut at its end.
fn small(text: &str, ctx: &Painter<'_>) -> Div {
    div()
        .text_size(ctx.theme.text.xs)
        .truncate()
        .child(plain(text))
}

/// A text of the preview, drawn character for character (F415).
fn plain(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}
