//! Mouse over the thread (F560): press, drag, release, and the thread that
//! scrolls when the pointer leaves it. The events are those of the whole
//! window: a selection goes on over the composer and beyond.

use std::time::Instant;

use gpui::{
    AnyElement, App, DispatchPhase, Div, Hitbox, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Styled as _, Window, canvas,
    div,
};

use super::ThreadText;
use crate::chat_list::ThreadScroll;
use crate::intents::Intents;
use crate::views::{Ctx, rich_text};

/// The thread `list`, its text selectable. What is drawn over the messages
/// (hover bar, menu) keeps its presses; a click on a link is told before the
/// elements under it.
pub(crate) fn selectable(list: impl IntoElement, ctx: &Ctx) -> Div {
    let text = ctx.chat_list.text();
    let (under, over) = (text.clone(), text.clone());
    let scroll = ctx.chat_list.thread_scroll();
    let intents = ctx.intents.clone();
    div()
        .relative()
        .size_full()
        .child(layer(move |hitbox, window| {
            under.repaint();
            on_press(under, hitbox, window);
        }))
        .child(list)
        .child(layer(move |hitbox, window| {
            on_drag(over.clone(), scroll.clone(), window);
            on_release(over.clone(), hitbox, intents, window);
            follow_pointer(over, scroll, window);
        }))
}

/// Draws nothing: `paint` registers what listens, before or after the list.
fn layer(paint: impl FnOnce(Hitbox, &mut Window) + 'static) -> AnyElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| paint(hitbox, window),
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// A left press removes the selection wherever it is, then starts another if
/// it is on the thread and nothing on it took the press.
fn on_press(text: ThreadText, hitbox: Hitbox, window: &mut Window) {
    let view = window.current_view();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if event.button != MouseButton::Left {
            return;
        }
        match phase {
            DispatchPhase::Capture => {
                if text.dismiss() {
                    cx.notify(view);
                }
            }
            DispatchPhase::Bubble => {
                if hitbox.is_hovered(window) {
                    text.press(event.position, event.click_count);
                    cx.notify(view);
                }
            }
        }
    });
}

fn on_drag(text: ThreadText, scroll: ThreadScroll, window: &mut Window) {
    let view = window.current_view();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture || !text.is_held() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            // Released where the window does not hear it.
            text.release(event.position);
        } else if text.drag(event.position, &scroll) {
            cx.notify(view);
        }
    });
}

/// The gesture ends whoever takes the release; what was clicked acts in its
/// turn.
fn on_release(text: ThreadText, hitbox: Hitbox, intents: Intents, window: &mut Window) {
    let mut clicked = None;
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx: &mut App| {
        if event.button != MouseButton::Left {
            return;
        }
        match phase {
            DispatchPhase::Capture => clicked = text.release(event.position),
            DispatchPhase::Bubble => {
                let target = clicked.take().filter(|_| hitbox.is_hovered(window));
                if let Some(target) = target {
                    rich_text::act(&target, event.position, &intents, window, cx);
                }
            }
        }
    });
}

/// While the button is down, looks at the frame that follows each draw.
fn follow_pointer(text: ThreadText, scroll: ThreadScroll, window: &mut Window) {
    if !text.is_held() {
        return;
    }
    let view = window.current_view();
    window.on_next_frame(move |_, cx| {
        if text.frame(&scroll, Instant::now()) {
            cx.notify(view);
        }
    });
}
