//! What is drawn over the picture of a video in the call view (F154, F462,
//! F463): its name, its volume and its buttons, reduced to their icon when
//! room is short (F263). At rest the picture is left alone: the name only
//! stays when there are several videos. The rest comes with the pointer, or
//! with the keyboard: Tab goes from tile to tile and through the buttons of
//! the one it is on, Enter does what a click does. Drawn by the layer of the
//! videos ([`super::viewer`]).

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{
    Intent, TileView, VideoButton, VideoButtonView, VideoId, ViewerSoundView,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, FocusHandle, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, SharedString, Size, Stateful, StatefulInteractiveElement as _,
    Styled as _, div, svg,
};

use super::controls::chip;
use super::fit::fit;
use super::slider::slider;
use super::widgets::{caption, clickable, keep_focus, raised, watchers};
use crate::icons;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

/// Group of the tile, whose hover shows the buttons.
const GROUP: &str = "video-tile";

/// A tile and what it needs to be drawn over its picture.
pub(crate) struct Tile {
    pub(crate) view: TileView,
    pub(crate) focus: FocusHandle,
    /// The keyboard is on the tile or on one of its buttons.
    pub(crate) focused: bool,
    /// Tile whose volume is being dragged: the bar it is in must not go away
    /// under the pointer.
    pub(crate) dragged: Rc<Cell<Option<VideoId>>>,
    /// Something is dragged in the window.
    pub(crate) dragging: bool,
    /// It follows the pointer: a bubble (F482).
    pub(crate) moves: bool,
    pub(crate) intents: Intents,
    pub(crate) theme: Rc<Theme>,
}

/// The picture of the tile (`None`: in fullscreen), with what goes over it,
/// at the size of its place.
pub(crate) fn render(tile: &Tile, picture: Option<AnyElement>, room: Size<Pixels>) -> AnyElement {
    let t = &*tile.theme;
    let video = tile.view.viewer.video;
    let base = div()
        .id(id(video))
        .group(GROUP)
        .track_focus(&tile.focus)
        .relative()
        .size_full()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, keep_focus)
        .children(picture)
        .child(if tile.view.viewer.seated() {
            over_seat(tile, room)
        } else {
            over(tile, room)
        })
        // The keyboard is here: a frame over the picture.
        .when(tile.focused, |tile| {
            tile.child(
                div()
                    .absolute()
                    .inset_0()
                    .border(t.size.border_thick)
                    .border_color(t.color.accent),
            )
        });
    let base = if tile.moves {
        super::bubble::draggable(base, video)
    } else {
        base
    };
    match tile.view.click {
        // What is under it does not take the click too: the profile of a
        // participant, whose rectangle this is (F479).
        Some(click) => base
            .block_mouse_except_scroll()
            .when(!tile.moves, |tile| tile.cursor_pointer())
            .on_click(tile.intents.on_click(Intent::Video(click)))
            .into_any_element(),
        None => base.into_any_element(),
    }
}

fn id(video: VideoId) -> SharedString {
    format!("video-tile-{}-{:?}", video.user, video.kind).into()
}

/// Name and controls, at the top: on one line, or on several in a small tile.
fn over(tile: &Tile, room: Size<Pixels>) -> Div {
    let t = &*tile.theme;
    let place = div().absolute().top_0().left_0().w_full().p(t.space.xs);
    if room.width >= t.viewer.line_from {
        place.child(fit(
            line("video-line-labels", tile, labels(tile)),
            line("video-line-icons", tile, icons(tile, 0)),
            t.viewer.title_min,
        ))
    } else {
        let volume = tile.view.viewer.sound.as_ref();
        let volume = volume.filter(|_| room.height >= t.viewer.volume_from);
        place
            .flex()
            .flex_col()
            .items_start()
            .gap(t.space.xs)
            .child(name(tile).max_w_full())
            .child(
                at_hand(tile)
                    .max_w_full()
                    .flex_col()
                    .children(volume.map(|sound| {
                        let volume = volume_of(sound, tile);
                        volume.w(t.size.call_volume).max_w_full()
                    }))
                    .child(icons(tile, 0).flex_wrap()),
            )
    }
}

/// A webcam at the place of a photo, or over a share, has its name elsewhere
/// and is small: only its buttons, in a corner (F478, F482), the last ones when
/// there is no room for all. "Hide" is the last, and the first, "Enlarge", is
/// what a click on the webcam does too.
fn over_seat(tile: &Tile, room: Size<Pixels>) -> Div {
    let t = &*tile.theme;
    let place = div().absolute().top_0().right_0().p(t.space.xs);
    let button = t.size.icon_sm + (t.space.sm + t.size.border) * 2. + t.space.xs;
    let fitting = (room.width - t.space.xs * 3.) / button;
    let missing = tile
        .view
        .buttons
        .len()
        .saturating_sub((fitting as usize).max(1));
    place.child(at_hand(tile).child(icons(tile, missing)))
}

/// One version of the line; `id` tells the two apart. The name has no width
/// of its own: the line's least width is that of the rest.
fn line(id: &'static str, tile: &Tile, buttons: Div) -> Stateful<Div> {
    let t = &*tile.theme;
    let sound = tile.view.viewer.sound.as_ref();
    let volume = sound.map(|sound| volume_of(sound, tile).w(t.size.call_volume).flex_none());
    div()
        .id(id)
        .flex()
        .w_full()
        .items_start()
        .justify_between()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .flex_1()
                .flex_basis(t.viewer.title_basis)
                .min_w_0()
                .child(name(tile)),
        )
        .child(
            at_hand(tile)
                .flex_none()
                .items_center()
                .gap(t.space.x2l)
                .children(volume)
                .child(buttons.flex_none()),
        )
}

/// Title and state of the video.
fn name(tile: &Tile) -> Div {
    let t = &*tile.theme;
    let viewer = &tile.view.viewer;
    let who = viewer.watchers.clone();
    let who = who.map(|text| watchers("video-watchers", text, t));
    let plate = raised(t)
        .min_w_0()
        .overflow_hidden()
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .child(
            div()
                .truncate()
                .text_size(t.text.sm)
                .font_weight(t.weight.semibold)
                .child(SharedString::from(viewer.title.clone())),
        )
        .children(
            viewer
                .status
                .clone()
                .map(|text| caption(text, t).truncate()),
        )
        .children(who);
    if tile.view.named {
        plate
    } else {
        shown_at_hand(plate, tile)
    }
}

/// Plate of the controls, shown with the pointer on the tile, the keyboard in
/// it, or its volume being dragged.
fn at_hand(tile: &Tile) -> Div {
    let t = &*tile.theme;
    let (dragged, video) = (Rc::clone(&tile.dragged), tile.view.viewer.video);
    let plate = raised(t)
        .flex()
        .gap(t.space.xs)
        .p(t.space.xs)
        .rounded(t.radius.sm)
        // A press between the buttons, or on the volume, is not a click on
        // the picture. The buttons, drawn after, act first.
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            dragged.set(Some(video));
            window.prevent_default();
            cx.stop_propagation();
        });
    shown_at_hand(plate, tile)
}

fn shown_at_hand(plate: Div, tile: &Tile) -> Div {
    // GPUI hovers nothing during a drag.
    let held = tile.dragging && tile.dragged.get() == Some(tile.view.viewer.video);
    if tile.focused || held {
        plate
    } else {
        plate
            .invisible()
            .group_hover(GROUP, |style| style.visible())
    }
}

/// The slider of the volume, whose caller sets the width: that of its text
/// would change with the value, and move the bar under the pointer.
fn volume_of(sound: &ViewerSoundView, tile: &Tile) -> Div {
    slider(&sound.volume, "video-volume", &tile.intents, &tile.theme)
}

/// The buttons with their label.
fn labels(tile: &Tile) -> Div {
    let t = &*tile.theme;
    let buttons = tile.view.buttons.iter().map(|button| {
        let on_click = button
            .intent
            .map(|intent| tile.intents.on_click_here(Intent::Video(intent)));
        reachable(
            chip(
                id_of(button.button),
                button.label.clone(),
                false,
                on_click,
                t,
            ),
            button,
            t,
        )
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .children(buttons)
}

/// The buttons after the first `skipped`, reduced to their icon, the size of a
/// chip; their label in the tooltip.
fn icons(tile: &Tile, skipped: usize) -> Div {
    let t = &*tile.theme;
    let buttons = tile.view.buttons.iter().skip(skipped).map(|button| {
        let base = div()
            .id(id_of(button.button))
            .flex()
            .items_center()
            .justify_center()
            .px(t.space.sm)
            .py(t.space.hair)
            .rounded(t.radius.sm)
            .border(t.size.border)
            .border_color(t.color.border_strong)
            .bg(t.color.field)
            .child(
                svg()
                    .path(icons::video_button(button.button))
                    .size(t.size.icon_sm)
                    .text_color(t.color.text),
            )
            .tooltip(Tooltip::text(button.label.clone()));
        let on_click = button
            .intent
            .map(|intent| tile.intents.on_click_here(Intent::Video(intent)));
        reachable(clickable(base, on_click, t), button, t)
    });
    div()
        .flex()
        .items_center()
        .gap(t.space.xs)
        .children(buttons)
}

/// An active button takes the keyboard, by Tab only: a press leaves it where
/// it is.
fn reachable(base: Stateful<Div>, button: &VideoButtonView, t: &Theme) -> Stateful<Div> {
    let ring = t.color.accent;
    base.when(button.intent.is_some(), |base| {
        base.tab_index(0)
            .focus(move |style| style.border_color(ring))
            .on_mouse_down(MouseButton::Left, keep_focus)
    })
}

/// Names a button among those of its tile: the two sides of a switch are the
/// same one, which keeps the keyboard when it is pressed.
fn id_of(button: VideoButton) -> &'static str {
    match button {
        VideoButton::Mute | VideoButton::Unmute => "video-sound",
        VideoButton::Enlarge | VideoButton::Grid => "video-size",
        VideoButton::Fullscreen | VideoButton::ExitFullscreen => "video-fullscreen",
        VideoButton::OpenWindow => "video-window",
        VideoButton::Stop => "video-stop",
        VideoButton::Hide => "video-hide",
    }
}
