//! Simple text tooltip.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div,
};

use crate::theme;

/// Characters a tooltip shows on one line; beyond, the end could be out of the
/// smallest window.
const ONE_LINE: usize = 70;

/// Tooltip showing a text.
pub(crate) struct Tooltip(SharedString);

impl Tooltip {
    /// Constructor for `.tooltip(...)`.
    pub(crate) fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        // A tooltip is as wide as its text: a long one gets a width to wrap in.
        let long = self.0.chars().count() > ONE_LINE;
        div()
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
            .child(self.0.clone())
    }
}
