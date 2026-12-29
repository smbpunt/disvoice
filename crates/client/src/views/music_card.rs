//! The card of the music of a voice channel (F527): near the click, in the
//! right column while a video is watched in the call, or at the top of the
//! queue of the music. The same content everywhere; what is absent from the
//! view is not theirs, `client-core` has already decided.

use disvoice_client_core::app::{
    FloatingMusicView, MusicCardView, MusicControlsView, MusicToggleView, QueueButtonView,
    SliderView, TimeView,
};
use disvoice_client_core::i18n::{CommonLabel, PlaybackLabel};
use gpui::{
    AnyElement, Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div,
};

use super::controls::by_tab;
use super::playback::{icon_box, track};
use super::playing::{disc, tag};
use super::widgets::{caption, card_surface, clickable, keep_focus};
use super::{Ctx, Pen, member_card, slider};
use crate::playback_icons;
use crate::tooltip::Tooltip;

/// Where a card is drawn: two may be on screen, and GPUI tells their elements
/// apart by name.
#[derive(Clone, Copy)]
pub(crate) struct Spot(&'static str);

const FLOATING: Spot = Spot("floating");
pub(crate) const COLUMN: Spot = Spot("column");
const QUEUE: Spot = Spot("queue");

impl Spot {
    fn id(self, what: &str) -> SharedString {
        format!("music-{}-{what}", self.0).into()
    }
}

/// Near the click that opened it.
pub(crate) fn floating(view: &FloatingMusicView, ctx: &Ctx) -> AnyElement {
    let t = ctx.theme;
    let content = stacked(ctx)
        .p(t.space.x2l)
        .child(header(&view.card, FLOATING, ctx))
        .child(body(&view.card, FLOATING, ctx));
    member_card::floating("music-card", view.placement, content, ctx)
}

/// Under its [`header`], in the right column.
pub(crate) fn in_column(view: &MusicCardView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    div()
        .id("music-column")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(t.space.md)
        .py(t.space.sm)
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(body(view, COLUMN, ctx))
}

/// At the top of its queue.
pub(crate) fn in_queue(view: &MusicCardView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    card_surface(t).flex_none().rounded(t.radius.lg).child(
        stacked(ctx)
            .px(t.space.lg)
            .py(t.space.md)
            .child(header(view, QUEUE, ctx))
            .child(body(view, QUEUE, ctx)),
    )
}

fn stacked(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.xl)
        .text_color(t.color.text)
}

/// Its picture, "Musique", who asked for the item, and the cross.
pub(crate) fn header(view: &MusicCardView, spot: Spot, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let name = div()
        .text_size(t.text.xl)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(view.playing.label.clone()));
    let close = view.close.as_ref().map(|close| {
        let label = CommonLabel::Close.text(ctx.lang);
        let cross = member_card::cross(spot.id("close"), label, close, ctx)
            .rounded(t.radius.xs)
            .border(t.size.border)
            .border_color(t.color.transparent);
        by_tab(cross, t)
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.lg)
        .text_color(t.color.text)
        .child(disc(&view.playing, (t.size.tile, t.size.icon_lg), t))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t.space.sm)
                        .child(name)
                        .child(tag(ctx)),
                )
                .child(caption(view.requester.clone(), t).truncate()),
        )
        .children(close)
}

/// The title, the state, the progress, my volume, then the buttons.
fn body(view: &MusicCardView, spot: Spot, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let line = |text: &String| {
        div()
            .whitespace_normal()
            .text_color(t.color.text)
            .child(SharedString::from(text.clone()))
    };
    let state = view.state.as_ref();
    let volume = view.volume.as_ref();
    stacked(ctx)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(t.space.xs)
                .child(line(&view.playing.title).text_size(t.text.md))
                .children(state.map(|state| line(state).text_size(t.text.sm))),
        )
        .child(progress(view, spot, ctx))
        .children(volume.map(|volume| self::volume(volume, spot, ctx)))
        .children(buttons(view, spot, ctx))
}

/// The bar over its times, which do not move it under the pointer.
fn progress(view: &MusicCardView, spot: Spot, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let bar = view.progress.as_ref();
    let bar = bar.map(|bar| track(bar, &spot.id("position"), Pen::from(ctx)));
    let TimeView { elapsed, length } = view.time.clone();
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .children(bar.map(|bar| div().flex().child(bar)))
        .child(
            div()
                .flex()
                .justify_between()
                .child(caption(elapsed, t))
                .children(length.map(|length| caption(length, t))),
        )
}

/// What I hear of it, for me alone (F526).
fn volume(view: &SliderView, spot: Spot, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let id = spot.id("volume");
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            div()
                .flex()
                .justify_between()
                .gap(t.space.md)
                .child(caption(view.label.clone(), t))
                .child(caption(view.value.clone(), t)),
        )
        .child(slider::reachable(view, &id, ctx.intents, t))
}

/// "Pause" and "Suivant" for whoever controls the music, then "File".
fn buttons(view: &MusicCardView, spot: Spot, ctx: &Ctx) -> Option<Div> {
    let controls = view.controls.as_ref();
    let queue = view.queue.as_ref();
    if controls.is_none() && queue.is_none() {
        return None;
    }
    let t = ctx.theme;
    let orders = controls.map(|MusicControlsView { toggle, next }| {
        let (label, intent) = next;
        let base = labelled(spot.id("next"), playback_icons::NEXT, label, ctx);
        let on_click = ctx.intents.on_click_here(intent.clone());
        let next = by_tab(clickable(base, Some(on_click), t), t);
        [self::toggle(toggle, spot, ctx), next]
    });
    Some(
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.sm)
            .pt(t.space.xl)
            .border_t(t.size.border)
            .border_color(t.color.border_strong)
            .children(orders.into_iter().flatten())
            .children(queue.map(|queue| queue_button(queue, spot, ctx))),
    )
}

/// Greyed, it does nothing and the keyboard goes past it.
fn toggle(view: &MusicToggleView, spot: Spot, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let icon = if view.paused {
        playback_icons::PLAY
    } else {
        playback_icons::PAUSE
    };
    let base = labelled(spot.id("toggle"), icon, &view.label, ctx);
    let button = match view.intent.clone() {
        Some(intent) => {
            let on_click = ctx.intents.on_click_here(intent);
            by_tab(clickable(base, Some(on_click), t), t)
        }
        None => base.opacity(t.opacity.disabled),
    };
    button.tooltip(Tooltip::text(view.hint.clone()))
}

/// Opens or closes the queue of the music, with how many wait.
fn queue_button(view: &QueueButtonView, spot: Spot, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let label = PlaybackLabel::QueueShort.text(ctx.lang);
    let base = labelled(spot.id("queue"), playback_icons::QUEUE, label, ctx);
    let count = view.count.clone();
    let base = base.children(count.map(|count| caption(count, t).text_color(t.color.text)));
    let base = if view.open {
        base.bg(t.color.selected)
    } else {
        base
    };
    let on_click = ctx.intents.on_click_here(view.intent.clone());
    let button = clickable(base, Some(on_click), t).tooltip(Tooltip::text(view.label.clone()));
    by_tab(button, t)
}

/// A button with its icon and its text.
fn labelled(id: SharedString, icon: &'static str, label: &str, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    icon_box(id, icon, t)
        .text_size(t.text.sm)
        .font_weight(t.weight.medium)
        .text_color(t.color.text)
        .child(SharedString::from(label.to_owned()))
}
