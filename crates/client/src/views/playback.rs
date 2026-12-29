//! The banners of what a voice channel plays (F528): that of the music in the
//! call view, and that of a queue at its top. The bar of the video is in
//! [`super::video_bar`]. What each person may do is already sorted out by
//! `client-core`: what is absent here is not theirs. A banner has a
//! strip of its own and never goes over a video.

use disvoice_client_core::app::{
    Intent, MusicLostView, PlaybackBannerView, PlaybackControlsView, QueueButtonView, SliderView,
    SpeedView,
};
use disvoice_client_core::i18n::CommonLabel;
use gpui::{
    Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::controls::{by_tab, chip};
use super::playing::{kind_id, pictogram};
use super::slider;
use super::widgets::{caption, captioned, card_surface, clickable, keep_focus, link, one_line};
use super::{Ctx, Pen};
use crate::theme::Theme;
use crate::tooltip::{TipSide, Tooltip};
use crate::{icons, playback_icons};

/// The banner (F528), as wide as its place: the title, the time, then the
/// buttons and the volume, which go to the next line when room is short.
/// `place` tells apart that of the call view and that of the queue.
pub(crate) fn banner<'a>(
    view: &PlaybackBannerView,
    place: &'static str,
    ctx: impl Into<Pen<'a>>,
) -> Div {
    let ctx = ctx.into();
    let t = ctx.theme;
    let place = &format!("{place}-{}", kind_id(view.playing.kind));
    let mine = view.my_volume.as_ref();
    let queue = view.queue.as_ref();
    card_surface(t)
        .rounded(t.radius.lg)
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.xs)
        .px(t.space.lg)
        .py(t.space.sm)
        .child(heading(view, place, ctx))
        .child(progress(view, place, ctx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(t.space.sm)
                .children(
                    view.controls
                        .as_ref()
                        .map(|view| controls(view, place, ctx)),
                )
                .children(queue.map(|button| queue_button(button, place, ctx)))
                .children(mine.map(|slider| volume(slider, place, ctx))),
        )
}

/// Pictogram, title, then who asked for it and the state.
fn heading(view: &PlaybackBannerView, place: &str, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    let playing = &view.playing;
    let state = view.state.clone();
    let whole = format!(
        "{} \u{b7} {} \u{b7} {}",
        playing.title, playing.label, view.requester
    );
    div()
        .id(SharedString::from(format!("playback-{place}-title")))
        .flex()
        .items_center()
        .gap(t.space.sm)
        .child(pictogram(playing, t))
        .child(
            one_line(playing.title.clone())
                .text_size(t.text.sm)
                .font_weight(t.weight.semibold)
                .text_color(t.color.text),
        )
        .child(
            caption(view.requester.clone(), t)
                .flex_1()
                .min_w_0()
                .truncate(),
        )
        .children(state.map(|state| {
            caption(state, t)
                .flex_none()
                .text_color(t.color.accent_text)
        }))
        .tooltip(Tooltip::text(whole))
}

/// The bar, to be moved or only read, and the time.
fn progress(view: &PlaybackBannerView, place: &str, ctx: Pen) -> Div {
    let t = ctx.theme;
    let id = format!("playback-{place}-position");
    let bar = view.progress.as_ref().map(|bar| {
        let drawn = if bar.movable {
            slider::reachable(&bar.slider, &id, ctx.intents, t)
        } else {
            slider::still(&bar.slider, &id, t)
        };
        let label = Tooltip::text(bar.slider.label.clone());
        drawn.flex_1().min_w_0().tooltip(label)
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .children(bar)
        .child(caption(view.time.to_string(), t).flex_none())
}

/// My volume: its icon, its bar, its value.
fn volume(view: &SliderView, place: &str, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    let id = format!("playback-{place}-mine");
    let SliderView { label, value, .. } = view;
    let track = slider::reachable(view, &id, ctx.intents, t).flex_1();
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(t.space.xs)
        .child(
            svg()
                .path(icons::HEADPHONES)
                .size(t.size.icon_sm)
                .flex_none()
                .text_color(t.color.secondary),
        )
        .child(track)
        .child(caption(value.clone(), t).flex_none().w(t.banner.value))
        .tooltip(Tooltip::text(format!("{label} \u{b7} {value}")))
        .flex_1()
        .flex_basis(t.banner.volume)
        .max_w(t.size.call_volume)
}

/// Pause or play again, next, and the speeds of a video.
fn controls(view: &PlaybackControlsView, place: &str, ctx: Pen) -> Div {
    let t = ctx.theme;
    let toggle = if view.paused {
        playback_icons::PLAY
    } else {
        playback_icons::PAUSE
    };
    let id = |what: &str| format!("playback-{place}-{what}");
    let speeds = view.speeds.iter().enumerate();
    let speeds =
        speeds.map(|(rank, one)| speed(format!("playback-{place}-speed-{rank}"), one, ctx));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.xs)
        .child(button(id("toggle"), toggle, &view.toggle, ctx))
        .child(button(id("next"), playback_icons::NEXT, &view.next, ctx))
        .children(speeds)
}

/// Button reduced to its icon, its label in the tooltip.
fn button(
    id: String,
    icon: &'static str,
    (label, intent): &(String, Intent),
    ctx: Pen,
) -> Stateful<Div> {
    let t = ctx.theme;
    let base = icon_box(id, icon, t);
    let on_click = ctx.intents.on_click_here(intent.clone());
    let button = clickable(base, Some(on_click), t).tooltip(Tooltip::text(label.clone()));
    by_tab(button, t)
}

/// An icon in the box of a chip.
fn icon_box(id: String, icon: &'static str, t: &Theme) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(t.space.xs)
        .px(t.space.sm)
        .py(t.space.xs)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(
            svg()
                .path(icon)
                .size(t.size.icon_sm)
                .flex_none()
                .text_color(t.color.text),
        )
}

fn speed(id: String, view: &SpeedView, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    let on_click = ctx.intents.on_click_here(view.intent.clone());
    let button = chip(
        SharedString::from(id),
        view.label.clone(),
        view.chosen,
        Some(on_click),
        t,
    );
    by_tab(button.tooltip(Tooltip::text(view.hint.clone())), t)
}

/// Opens or closes the queue, with how many wait.
fn queue_button(view: &QueueButtonView, place: &str, ctx: Pen) -> Stateful<Div> {
    let t = ctx.theme;
    let base = icon_box(format!("playback-{place}-queue"), playback_icons::QUEUE, t);
    let base = if view.open {
        base.bg(t.color.selected)
    } else {
        base
    };
    let base = base.children(
        view.count
            .clone()
            .map(|count| caption(count, t).text_color(t.color.text)),
    );
    let on_click = ctx.intents.on_click_here(view.intent.clone());
    let button = clickable(base, Some(on_click), t).tooltip(Tooltip::text(view.label.clone()));
    by_tab(button, t)
}

/// The banner of the music, between the header of the call view and what is
/// under it.
pub(crate) fn strip(view: &PlaybackBannerView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex_none()
        .px(t.space.md)
        .pb(t.space.md)
        // A press in it leaves the keyboard where it is.
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(banner(view, "call", ctx))
}

/// The music of the channel was lost (F549): a strip under the banner, until
/// it is closed.
pub(crate) fn music_lost(view: &MusicLostView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let text = caption(view.text.clone(), t).whitespace_normal();
    let notice = lost_notice(text.id("music-lost"), view, ctx);
    div()
        .flex_none()
        .px(t.space.md)
        .pb(t.space.md)
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(notice)
}

/// The same on one line, its whole text under the pointer: in the place of the
/// title of the call, over the player, which keeps its room (F532).
pub(crate) fn music_lost_line(view: &MusicLostView, ctx: &Ctx) -> Div {
    let text = captioned(one_line(view.text.clone()), ctx.theme)
        .id("music-lost")
        .tooltip(Tooltip::on(TipSide::Above, view.text.clone()));
    lost_notice(text, view, ctx).on_mouse_down(MouseButton::Left, keep_focus)
}

fn lost_notice(text: Stateful<Div>, view: &MusicLostView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let label = CommonLabel::Close.text(ctx.lang);
    let on_click = ctx.intents.on_click(view.close.clone());
    card_surface(t)
        .rounded(t.radius.lg)
        .flex()
        .items_center()
        .gap(t.space.md)
        .px(t.space.lg)
        .py(t.space.sm)
        .child(text.flex_1().min_w_0().text_color(t.color.text))
        .child(link("music-lost-close", label, on_click, t).flex_none())
}
