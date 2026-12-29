//! Simple text tooltip.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyView, App, AppContext as _, Context, Empty, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Window, div,
};

use crate::theme;

/// Characters a tooltip shows on one line; beyond, the end could be out of the
/// smallest window.
const ONE_LINE: usize = 70;

/// Width of a character, in parts of the size of the text: enough to know
/// whether a tooltip would leave the window.
const CHARACTER: f32 = 0.6;

/// Where a tooltip opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TipSide {
    /// Under the pointer, or over it at the bottom of the window.
    Below,
    /// Over the pointer: the YouTube player is just under, and would hide it.
    Above,
}

/// Tooltip showing a text.
pub(crate) struct Tooltip {
    text: SharedString,
    side: TipSide,
    /// Where the pointer was when it opened: GPUI leaves it there.
    opened_at: Pixels,
}

impl Tooltip {
    /// Constructor for `.tooltip(...)`.
    pub(crate) fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        Self::on(TipSide::Below, text)
    }

    /// The whole of a line, if it is `cut` once drawn; nothing otherwise. GPUI
    /// wants a tooltip before the width of the line is known.
    pub(crate) fn if_cut(
        cut: Rc<Cell<bool>>,
        whole: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text = Self::text(whole);
        move |window, cx| {
            if cut.get() {
                text(window, cx)
            } else {
                cx.new(|_| Empty).into()
            }
        }
    }

    /// The same as [`Self::text`], on this side of the pointer.
    pub(crate) fn on(
        side: TipSide,
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text = text.into();
        move |window, cx| {
            let text = text.clone();
            let opened_at = window.mouse_position().x;
            let tip = Tooltip {
                text,
                side,
                opened_at,
            };
            cx.new(|_| tip).into()
        }
    }
}

/// How far left of the pointer a tooltip starts to end in the window, GPUI
/// placing by itself only those that open below.
fn shift(width: Pixels, room: Pixels) -> Pixels {
    (room - width).min(Pixels::ZERO)
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        // A tooltip is as wide as its text: a long one gets a width to wrap in.
        let characters = self.text.chars().count();
        let long = characters > ONE_LINE;
        let tip = div()
            .debug_selector(|| "tooltip".into())
            .when(long, |tip| tip.w(t.size.dialog).whitespace_normal())
            .px(t.space.md)
            .py(t.space.xs)
            .rounded(t.radius.md)
            .border(t.size.border)
            .border_color(t.color.border)
            .bg(t.color.raised)
            .shadow(t.shadow.card.clone())
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.sm)
            .child(self.text.clone());
        match self.side {
            TipSide::Below => tip,
            TipSide::Above => {
                let width = if long {
                    t.size.dialog
                } else {
                    t.text.sm * (characters as f32 * CHARACTER) + (t.space.md + t.size.border) * 2.
                };
                let room = window.viewport_size().width - self.opened_at;
                let left = shift(width, room - t.space.md);
                // GPUI lays the box of no size at the pointer.
                div().relative().size_0().child(
                    tip.when(!long, |tip| tip.whitespace_nowrap())
                        .absolute()
                        .bottom(t.space.xs)
                        .left(left),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// F559: over the player, a long text stays whole in the window.
    #[test]
    fn a_tooltip_above_stays_in_the_window() {
        assert_eq!(shift(px(460.), px(500.)), px(0.));
        assert_eq!(shift(px(460.), px(300.)), px(-160.));
    }
}
