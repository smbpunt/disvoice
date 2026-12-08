//! Infobulle de texte simple.

use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div,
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::current(cx);
        div()
            .px(t.space.md)
            .py(t.space.xs)
            .rounded(t.radius.md)
            .border(t.size.border)
            .border_color(t.color.border)
            .bg(t.color.raised)
            .shadow(vec![t.shadow.card.clone()])
            .font_family(t.font.ui)
            .text_color(t.color.text)
            .text_size(t.text.sm)
            .child(self.0.clone())
    }
}
