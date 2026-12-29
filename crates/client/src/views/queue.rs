//! A queue of a voice channel in the right column (F528): what plays, when
//! nothing else on screen shows it, the music as on its card (F527), its buttons
//! (F562), then what waits, with "Retirer" for whoever may, in the order that an
//! admin changes by dragging a row ([`drag`]). Only the rows on screen are
//! drawn. Clicks in the column leave the focus where it is.

mod drag;

use std::sync::Arc;

use disvoice_client_core::app::{
    Intent, QueueButtonsView, QueueClearView, QueueItemView, QueueView,
};
use disvoice_client_core::i18n::CommonLabel;
use gpui::{
    Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, UniformList, div, uniform_list,
};

pub(crate) use drag::QueueScroll;

use super::controls::{by_tab, chip, danger_chip};
use super::modals::confirmation;
use super::playback::banner;
use super::playing::pictogram;
use super::widgets::{caption, keep_focus, link, one_line, section_label};
use super::{Ctx, music_card};
use crate::intents::Intents;
use crate::theme::Theme;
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

/// Name of the channel, what plays, the buttons, then what waits, in order.
pub(crate) fn list(queue: &QueueView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let playing = queue.banner.as_ref();
    let playing = playing.map(|view| banner(view, ctx).flex_none());
    let music = queue.music.as_ref();
    let music = music.map(|view| music_card::in_queue(view, ctx));
    let note = queue.note.clone();
    let actions = match &queue.clearing {
        Some(question) => Some(clearing(question, ctx)),
        None => (!queue.buttons.is_empty()).then(|| buttons(&queue.buttons, ctx)),
    };
    let scroll = ctx.queue_scroll.clone();
    div()
        .id("queue")
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .flex_1()
        .min_h_0()
        // In a low window, what is over the rows does not hide them all.
        .overflow_y_scroll()
        .on_mouse_down(MouseButton::Left, keep_focus)
        .on_drag_move(move |event, window, cx| scroll.follow(event, window, cx))
        .on_drop(drag::dropped_beyond(ctx.queue_scroll, queue, ctx.intents))
        .child(
            one_line(queue.channel.clone())
                .flex_none()
                .px(t.space.md)
                .text_size(t.text.sm)
                .text_color(t.color.secondary),
        )
        .children(playing)
        .children(music)
        .children(actions)
        .children(note.map(|note| caption(note, t).flex_none().px(t.space.md)))
        .children((!queue.items.is_empty()).then(|| rows(queue, ctx)))
}

/// "Suivant", "Vider la file" or "Retirer mes demandes", "Tout arrêter".
fn buttons(view: &QueueButtonsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let all = [
        ("queue-next", &view.next),
        ("queue-clear", &view.clear),
        ("queue-stop", &view.stop),
    ];
    let shown = all.into_iter().filter_map(|(id, button)| {
        let (label, intent) = button.clone()?;
        let on_click = ctx.intents.on_click_here(intent);
        Some(by_tab(chip(id, label, false, Some(on_click), t), t))
    });
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .gap(t.space.sm)
        .px(t.space.md)
        .children(shown)
}

/// The question of "Vider la file", in the place of the buttons: a window over
/// the call would pause the video that is watched (F533).
fn clearing(view: &QueueClearView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let click = |intent: &Intent| ctx.intents.on_click_here(intent.clone());
    let (keep, on_keep) = &view.keep;
    let (clear, on_clear) = &view.clear;
    let keep = chip("queue-keep", keep.clone(), false, Some(click(on_keep)), t);
    let clear = danger_chip("queue-clear-all", clear.clone(), click(on_clear), t);
    let actions = div().child(by_tab(keep, t)).child(by_tab(clear, t));
    confirmation(&view.question, actions, t).flex_none()
}

/// What waits: the rows out of sight are not built.
fn rows(queue: &QueueView, ctx: &Ctx) -> UniformList {
    let (id, movable) = (queue.id, queue.movable);
    let (items, intents) = (Arc::clone(&queue.items), ctx.intents.clone());
    let scroll = ctx.queue_scroll.clone();
    uniform_list("queue-items", items.len(), move |range, _, cx| {
        let theme = crate::theme::current(cx);
        let lit = scroll.lit(&items, cx);
        let drawn = items.get(range).unwrap_or_default().iter();
        let rows = drawn.map(|item| {
            let row = row(item, &intents, &theme);
            if movable {
                {
                    let lit = lit
                        .filter(|(onto, _)| *onto == item.entry)
                        .map(|(_, side)| side);
                    drag::movable(row, (id, item, &items), lit, (&intents, &theme))
                }
            } else {
                row
            }
        });
        rows.collect()
    })
    .track_scroll(ctx.queue_scroll.of(id).clone())
    .flex_1()
    .min_h(ctx.theme.size.queue_rows_min)
}

/// Number, title, who asked for it, "Retirer".
/// All the same height, with the room of the line that shows where a dragged
/// row would go.
fn row(item: &QueueItemView, intents: &Intents, t: &Theme) -> Stateful<Div> {
    let remove = item.remove.clone().map(|(label, intent)| {
        let id = SharedString::from(format!("queue-remove-{}", item.entry));
        let on_click = intents.on_click_here(intent);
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
        .id(SharedString::from(format!("queue-item-{}", item.entry)))
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .px(t.space.md)
        .py(t.space.xs)
        .border_y(t.size.border_thick)
        .border_color(t.color.transparent)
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
