//! Infobulle de texte simple.

use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, rgb,
};

use crate::theme;

/// Infobulle affichant un texte.
pub(crate) struct Tooltip(SharedString);

impl Tooltip {
    /// Constructeur pour `.tooltip(...)`.
    pub(crate) fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(theme::SERVERS_BG))
            .text_color(rgb(theme::TEXT))
            .text_sm()
            .child(self.0.clone())
    }
}
