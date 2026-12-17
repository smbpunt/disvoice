//! Blinking caret (F275): `CaretBlink`, in `client-core`, decides from the
//! executor's clock; this layer only keeps one timer that redraws the field
//! when the caret changes, and none when it does not blink.

use disvoice_client_core::app::CaretScene;
use gpui::{Context, Window};

use super::TextInput;

impl TextInput {
    /// Keystroke, caret move or text taken from the model: the caret is
    /// solid for a while.
    pub(super) fn touch_caret(&mut self, cx: &mut Context<Self>) {
        self.blink.touch(cx.background_executor().now());
    }

    /// Caret to draw at this frame, and the timer of the next change: it
    /// replaces the previous one, and is dropped (so cancelled) when the
    /// field loses the focus, the window goes to the background or a
    /// selection hides the caret. Both of those redraw the window, hence
    /// the field.
    pub(super) fn blink_caret(&mut self, window: &Window, cx: &mut Context<Self>) {
        let scene = CaretScene::new(
            self.focus.is_focused(window),
            window.is_window_active(),
            !self.state.selection().is_empty(),
        );
        let frame = self.blink.frame(cx.background_executor().now(), scene);
        self.caret_shown = frame.visible;
        self.blink_timer = frame.redraw_in.map(|delay| {
            cx.spawn(async move |input, cx| {
                cx.background_executor().timer(delay).await;
                // A field gone meanwhile has nothing left to draw.
                input.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }
}
