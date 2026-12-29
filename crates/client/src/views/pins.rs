//! Pins (F217 to F219), as the model prepared them: button of the
//! chat header, mark and pin lines of the thread, list of the
//! right column with the excerpt of each pin. Nothing is decided
//! here.

use disvoice_client_core::app::{
    ChatView, ExcerptLook, ExcerptPart, HistoryView, Intent, MessageView, PinIntent, PinItemView,
    PinsBody, PinsButton, PinsView,
};
use disvoice_client_core::i18n::{ChatText, PinsLabel};
use gpui::{
    AnyElement, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, div, font, svg,
};

use super::message::Painter;
use super::widgets::{caption, clickable, link};
use super::{Ctx, Pen, see_video};
use crate::icons;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Button of the chat header (F218): opens the pins list,
/// tinted with the accent while it is open; the same click closes it. Absent
/// when no message is pinned here.
pub(crate) fn header_button(chat: &ChatView, ctx: &Ctx) -> Option<impl IntoElement> {
    let t = ctx.theme;
    let c = &t.color;
    let (background, ink, border) = match chat.pins {
        PinsButton::Hidden => return None,
        PinsButton::Open => (c.accent_soft, c.accent_ink, c.accent),
        PinsButton::Closed => (c.field, c.text, c.border_strong),
    };
    let base = div()
        .id("chat-pins")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .p(t.space.sm)
        .rounded(t.radius.md)
        .border(t.size.border)
        .border_color(border)
        .bg(background)
        .child(svg().path(icons::PIN).size(t.size.icon).text_color(ink))
        .tooltip(Tooltip::text(PinsLabel::Title.text(ctx.lang)));
    let toggle = ctx.intents.on_click(Intent::Pins(PinIntent::Toggle));
    Some(clickable(base, Some(toggle), t))
}

/// Mark of a pinned message, next to its date (F219).
pub(crate) fn marker(painter: &Painter<'_>) -> Div {
    let t = painter.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .text_size(t.text.xs)
        .text_color(t.color.muted)
        .child(
            svg()
                .path(icons::PIN)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .child(PinsLabel::Pinned.text(painter.lang))
}

/// Thread message followed by its lines "Un message a été épinglé."
/// (F219), outside the message line: they are not messages.
pub(crate) fn with_notices(
    row: AnyElement,
    message: &MessageView,
    painter: &Painter<'_>,
) -> AnyElement {
    if message.pin.notices == 0 {
        return row;
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(row)
        .children((0..message.pin.notices).map(|_| notice(painter)))
        .into_any_element()
}

/// Discreet line, small and muted.
fn notice(painter: &Painter<'_>) -> Div {
    let t = painter.theme;
    div()
        .flex()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .font_family(t.font.ui)
        .text_size(t.text.xs)
        .text_color(t.color.muted)
        .child(
            svg()
                .path(icons::PIN)
                .size(t.size.icon_sm)
                .text_color(t.color.muted),
        )
        .child(PinsLabel::Notice.text(painter.lang))
}

/// List of pins, under the title of the right column (F218).
pub(crate) fn list(pins: &PinsView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let body: Vec<AnyElement> = match &pins.body {
        PinsBody::Loading => vec![
            caption(ChatText::Loading.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Empty => vec![
            caption(PinsLabel::Empty.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Unavailable => vec![
            caption(PinsLabel::Unavailable.text(ctx.lang), t)
                .px(t.space.md)
                .into_any_element(),
        ],
        PinsBody::Items(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| row(index, item, ctx).into_any_element())
            .collect(),
    };
    div()
        .id("pins")
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(body)
        .children(more(pins.more, ctx))
}

/// A pin: author, whose card a click on them opens (F308), date, start
/// of the text; a click elsewhere jumps to the message (F214).
fn row(index: usize, item: &PinItemView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let hover = t.color.hover;
    let video = item.video.as_ref();
    let video = video
        .map(|video| see_video::render(format!("pinned-video-{index}"), video, Pen::from(ctx)));
    div()
        .id(SharedString::from(format!("pinned-{index}")))
        .flex()
        .flex_col()
        .gap(t.space.hair)
        .px(t.space.md)
        .py(t.space.sm)
        .rounded(t.radius.md)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .min_w_0()
                .child(
                    div()
                        .id(SharedString::from(format!("pinned-author-{index}")))
                        .truncate()
                        .text_size(t.text.md)
                        .font_weight(t.weight.medium)
                        .text_color(t.color.text)
                        .hover(|style| style.underline())
                        // Opens the author's card, without jumping (F308).
                        .on_click(ctx.intents.on_open_card(item.author_card))
                        .child(SharedString::from(item.author.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(t.text.xs)
                        .text_color(t.color.muted)
                        .child(SharedString::from(item.time.clone())),
                ),
        )
        .child(
            div()
                .truncate()
                .text_size(t.text.sm)
                .child(excerpt(&item.excerpt, t)),
        )
        .children(video)
        .on_click(ctx.intents.on_click(item.jump.clone()))
}

/// Excerpt on one line: a spoiler stays hidden in it (F193); a word
/// found by the search is highlighted (F222).
pub(crate) fn excerpt(parts: &[ExcerptPart], t: &Theme) -> StyledText {
    let mut text = String::new();
    let mut runs = Vec::with_capacity(parts.len());
    for part in parts {
        text.push_str(&part.text);
        let (color, background) = match part.look {
            ExcerptLook::Text => (t.color.body, None),
            // Text and background of the same color: nothing can be read.
            ExcerptLook::Spoiler => (t.color.spoiler, Some(t.color.spoiler)),
            ExcerptLook::Highlight => (t.color.accent_ink, Some(t.color.accent_soft)),
        };
        runs.push(run(part.text.len(), color, background, t));
    }
    StyledText::new(text).with_runs(runs)
}

fn run(len: usize, color: Hsla, background_color: Option<Hsla>, t: &Theme) -> TextRun {
    TextRun {
        len,
        font: font(t.font.ui),
        color,
        background_color,
        underline: None,
        strikethrough: None,
    }
}

/// Bottom of the list: older pins to load, or loading.
fn more(more: HistoryView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    let row = div().flex().justify_center().py(t.space.md);
    match more {
        HistoryView::More => Some(row.child(link(
            "pins-more",
            ChatText::LoadOlder.text(ctx.lang),
            ctx.intents.on_click(Intent::Pins(PinIntent::More)),
            t,
        ))),
        HistoryView::Loading => Some(row.child(caption(ChatText::Loading.text(ctx.lang), t))),
        HistoryView::Complete => None,
    }
}
