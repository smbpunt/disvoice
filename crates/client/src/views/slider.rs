//! Sliders (R6): a continuous bar with its handle, that one clicks or
//! drags, and the microphone level bar that goes with the threshold.
//! The value under the pointer and the place of the handle come from
//! `client-core`; here, only the drawing and the unit conversion.

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{Intent, LevelView, Slider, SliderView, Step, TrackPoint};
use gpui::{
    AppContext as _, Bounds, Context, DefiniteLength, Div, InteractiveElement as _, IntoElement,
    KeyDownEvent, Keystroke, MouseButton, ParentElement as _, Pixels, Point, Render, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, relative,
};

use super::controls::by_tab;
use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::Theme;

/// Slider (R6): label and value, then a continuous bar with its
/// handle, at the place given by the model. A click or a drag on the
/// bar passes the touched point; `client-core` derives the value from it.
pub(crate) fn slider(view: &SliderView, id: &str, intents: &Intents, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            div()
                .flex()
                .justify_between()
                .gap(t.space.md)
                .child(caption(view.label.to_uppercase(), t).min_w_0().truncate())
                .child(caption(view.value.clone(), t).flex_none()),
        )
        .child(track(view, id, intents, t))
}

/// The bar alone, reached by Tab: an arrow moves it one step (F528).
pub(crate) fn reachable(
    view: &SliderView,
    id: &str,
    intents: &Intents,
    t: &Theme,
) -> Stateful<Div> {
    let (slider, keys) = (view.slider, intents.clone());
    let bar = track(view, id, intents, t)
        .border(t.size.border)
        .border_color(t.color.transparent)
        .rounded_full()
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            if let Some(step) = step(&event.keystroke) {
                cx.stop_propagation();
                keys.send(Intent::StepSlider(slider, step));
            }
        });
    by_tab(bar, t)
}

/// The bar alone, without a handle: it is read, not moved.
pub(crate) fn still(view: &SliderView, id: &str, t: &Theme) -> Stateful<Div> {
    let place = relative(f32::from(view.permille) / 1000.);
    div()
        .id(SharedString::from(format!("{id}-still")))
        .flex()
        .items_center()
        .h(t.size.slider_handle)
        .child(line(place, t))
}

/// What a key does on a bar.
fn step(key: &Keystroke) -> Option<Step> {
    let held = key.modifiers;
    if held.control || held.alt || held.shift || held.platform {
        return None;
    }
    match key.key.as_str() {
        "left" | "down" => Some(Step::Down),
        "right" | "up" => Some(Step::Up),
        _ => None,
    }
}

/// Drag in progress on the bar of a slider: only this slider follows the
/// pointer. Nothing is drawn under the pointer.
#[derive(Clone, Copy)]
struct SliderDrag(Slider);

impl Render for SliderDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Grabbable area of the slider: the bar and half a handle diameter
/// on each side, so that the whole handle can be grabbed at the bounds.
/// A press passes the touched point, then every movement of the drag,
/// even outside the bar; the release, on the bar or elsewhere,
/// ends the gesture. Nothing is redrawn at rest.
fn track(view: &SliderView, id: &str, intents: &Intents, t: &Theme) -> Stateful<Div> {
    let slider = view.slider;
    // Rectangle of the bar, recorded when it is placed on screen: the
    // points are counted from its left edge, not from the area.
    let placed: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
    let send_at = {
        let (placed, intents) = (Rc::clone(&placed), intents.clone());
        move |position| {
            if let Some(point) = placed.get().and_then(|bar| track_point(position, bar)) {
                intents.send(Intent::Slide(slider, point));
            }
        }
    };
    let (pressed, dragged) = (send_at.clone(), send_at);
    let (released, released_out) = (intents.clone(), intents.clone());
    div()
        .id(SharedString::from(format!("{id}-track")))
        // Without it, the bar has no width at all when what holds the slider
        // takes that of its texts (F557).
        .flex()
        .px(t.size.slider_handle / 2.)
        .cursor_pointer()
        .child(bar(view.permille, &placed, t))
        .on_mouse_down(MouseButton::Left, move |event, _, _| {
            pressed(event.position)
        })
        .on_drag(SliderDrag(slider), |drag, _, _, cx| cx.new(|_| *drag))
        .on_drag_move::<SliderDrag>(move |event, _, cx| {
            if event.drag(cx).0 == slider {
                dragged(event.event.position);
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, _, _| {
            released.send(Intent::ReleaseSlider(slider));
        })
        // Outside the area, only a drag in progress ends; the model
        // ignores the release of a slider that was not held.
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            if cx.has_active_drag() {
                released_out.send(Intent::ReleaseSlider(slider));
            }
        })
}

/// Drawing of the bar: the track, the part filled up to the handle,
/// the handle; `placed` receives the rectangle of the track.
fn bar(permille: u16, placed: &Rc<Cell<Option<Bounds<Pixels>>>>, t: &Theme) -> Div {
    let place = relative(f32::from(permille) / 1000.);
    let marker = {
        let placed = Rc::clone(placed);
        canvas(
            move |bounds, _, _| placed.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    };
    div()
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(t.size.slider_handle)
        .child(marker)
        .child(line(place, t))
        .child(handle(place, t))
}

/// The track and its part filled up to `place`.
fn line(place: DefiniteLength, t: &Theme) -> Div {
    div()
        .relative()
        .w_full()
        .h(t.size.slider_track)
        .rounded_full()
        .bg(t.color.selected)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(place)
                .rounded_full()
                .bg(t.color.accent),
        )
}

/// Handle, centered on its place.
fn handle(place: DefiniteLength, t: &Theme) -> Div {
    div()
        .absolute()
        .top_0()
        .left(place)
        .ml(-(t.size.slider_handle / 2.))
        .size(t.size.slider_handle)
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(t.color.raised)
        .bg(t.color.accent)
        .shadow(t.shadow.card.clone())
}

/// Unit conversion: pointer position in the window to whole
/// point of the bar.
fn track_point(position: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<TrackPoint> {
    let whole = |value: Pixels| f32::from(value).round();
    // Whole points of a window: fit in an i32, the negative
    // length of a crushed bar becomes 0 (refused).
    TrackPoint::new(
        whole(position.x - bounds.origin.x) as i32,
        whole(bounds.size.width).max(0.) as u32,
    )
}

/// Live microphone level, with the marked threshold (F20).
pub(crate) fn meter(level: Option<&LevelView>, threshold: u16, t: &Theme) -> Div {
    let fraction = |permille: u16| relative(f32::from(permille) / 1000.);
    let fill = level.map(|level| {
        let color = if level.above_threshold {
            t.color.online
        } else {
            t.color.muted
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(fraction(level.permille))
            .rounded(t.radius.xs)
            .bg(color)
    });
    // Same inset as the threshold bar: the marker is at the right of its
    // handle.
    div().px(t.size.slider_handle / 2.).child(
        div()
            .relative()
            .w_full()
            .h(t.size.meter)
            .rounded(t.radius.xs)
            .bg(t.color.selected)
            .children(fill)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(t.size.caret)
                    .left(fraction(threshold))
                    .bg(t.color.text),
            ),
    )
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    /// R6: the touched point is counted from the left edge of the bar,
    /// in whole points, even beyond its edges.
    #[test]
    fn a_pointer_becomes_a_point_of_the_bar() {
        let bar = Bounds::new(point(px(100.), px(50.)), size(px(200.), px(16.)));
        let at = |x: f32| track_point(point(px(x), px(58.)), bar);
        assert_eq!(at(150.4), TrackPoint::new(50, 200));
        assert_eq!(at(100.), TrackPoint::new(0, 200));
        assert_eq!(at(320.), TrackPoint::new(220, 200));
        assert_eq!(at(60.), TrackPoint::new(-40, 200));
        let empty = Bounds::new(point(px(0.), px(0.)), size(px(0.), px(16.)));
        assert_eq!(track_point(point(px(5.), px(5.)), empty), None);
    }

    /// F557: a bar is as long as its place, whatever the texts around: `flex` is
    /// what gives it a width (the client has no rendering in tests).
    #[test]
    fn the_track_gives_its_length_to_the_bar() {
        let code = include_str!("slider.rs");
        let track = code.split("fn track(").nth(1).expect("track");
        let styles = track.split(".child(bar(").next().expect("styles");
        assert!(styles.contains("-track") && styles.contains("\n        .flex()\n"));
        let bar = code.split("\nfn bar(").nth(1).expect("bar");
        let bar = bar.split("\n}").next().expect("body");
        assert!(bar.contains(".w_full()"));
    }

    /// F528: the arrows move a bar that has the keyboard, a shortcut does not.
    #[test]
    fn arrows_move_the_bar() {
        let key = |keys| step(&Keystroke::parse(keys).expect("key"));
        for (keys, expected) in [
            ("left", Some(Step::Down)),
            ("down", Some(Step::Down)),
            ("right", Some(Step::Up)),
            ("up", Some(Step::Up)),
            ("shift-right", None),
            ("tab", None),
            ("a", None),
        ] {
            assert_eq!(key(keys), expected, "{keys}");
        }
    }
}
