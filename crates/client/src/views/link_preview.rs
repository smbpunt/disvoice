//! Preview of a message's first link (F384, F385), under its files and
//! above its reactions: a discreet card with a bar on its left, the name of
//! the site, the title in bold, the description on three lines at most and
//! the real domain in small (F418). Every text is drawn as it is, plain
//! (F415): no formatting, no link, no mention. A click on the card or on
//! its title sends the model's action, which asks before opening (F387);
//! the card itself opens nothing.
//!
//! The image of a direct link (F386) and the thumbnails are drawn by T147:
//! nothing of them is drawn yet, and nothing is fetched here.

use disvoice_client_core::app::{LinkPreviewView, MessageId, PreviewCardView};
use gpui::{
    AnyElement, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::message::Painter;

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
        // Drawn with its picture by T147.
        LinkPreviewView::Image(_) => None,
    }
}

fn card_view(id: MessageId, card: &PreviewCardView, ctx: &Painter<'_>) -> impl gpui::IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .id(SharedString::from(format!("link-preview-{id}")))
        .mt(t.space.sm)
        .w(t.pictures.card_width)
        .max_w_full()
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .border_l(t.size.border_thick)
        .border_color(t.color.border_strong)
        .bg(t.color.card)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .on_click(ctx.intents.on_click(card.open.clone()))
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
