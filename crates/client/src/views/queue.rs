//! A queue of a voice channel in the right column (F528): what plays, when
//! nothing else on screen shows it, the music as on its card (F527), then what waits, with "Retirer"
//! for whoever may. Clicks in the column leave the focus where it is.

use disvoice_client_core::app::{QueueItemView, QueueView};
use disvoice_client_core::i18n::CommonLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::{by_tab, chip};
use super::playback::banner;
use super::playing::pictogram;
use super::widgets::{caption, keep_focus, link, one_line, section_label};
use super::{Ctx, music_card};
use crate::tooltip::Tooltip;

/// Column title: which queue it is, and the button that closes it.
pub(crate) fn title(queue: &QueueView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let close = link(
        "queue-close",
        CommonLabel::Close.text(ctx.lang),
        ctx.intents.on_click(queue.close.clone()),
        t,
    )
    // Room for the frame of the keyboard.
    .border(t.size.border)
    .border_color(t.color.transparent)
    .rounded(t.radius.xs);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .child(section_label(&queue.title, t))
        .child(by_tab(close, t).flex_none())
}

/// Name of the channel, what plays, then what waits, in order.
pub(crate) fn list(queue: &QueueView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let playing = queue.banner.as_ref();
    let playing = playing.map(|view| banner(view, ctx));
    let music = queue.music.as_ref();
    let music = music.map(|view| music_card::in_queue(view, ctx));
    let note = queue.note.clone();
    let items = queue.items.iter().map(|item| row(item, ctx));
    div()
        .id("queue")
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(
            one_line(queue.channel.clone())
                .flex_none()
                .px(t.space.md)
                .text_size(t.text.sm)
                .text_color(t.color.secondary),
        )
        .children(playing)
        .children(music)
        .children(note.map(|note| caption(note, t).px(t.space.md)))
        .children(items)
}

/// Number, title, who asked for it, "Retirer".
fn row(item: &QueueItemView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let remove = item.remove.clone().map(|(label, intent)| {
        let id = SharedString::from(format!("queue-remove-{}", item.number));
        let on_click = ctx.intents.on_click_here(intent);
        by_tab(chip(id, label, false, Some(on_click), t), t).flex_none()
    });
    let whole = format!("{} \u{b7} {}", item.playing.title, item.playing.label);
    let title = div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .child(pictogram(&item.playing, t))
        .child(
            one_line(item.playing.title.clone())
                .text_size(t.text.sm)
                .text_color(t.color.text),
        );
    div()
        .id(SharedString::from(format!("queue-item-{}", item.number)))
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .child(caption(item.number.to_string(), t).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(caption(item.details.clone(), t).truncate()),
        )
        .children(remove)
        .tooltip(Tooltip::text(whole))
}
