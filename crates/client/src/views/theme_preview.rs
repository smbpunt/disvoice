//! Preview of the theme (F494): its backdrop, image included, and a sample of
//! what the client draws over it. The theme chosen applies at once: the
//! preview is that of the applied theme, whose backdrop the settings page
//! hides.

use disvoice_client_core::i18n::ThemeLabel;
use gpui::{App, Div, ParentElement as _, Styled as _, canvas, div};

use super::Ctx;
use super::widgets::{caption, panel, section_label, title_text};

pub(crate) fn render(ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let (width, height) = t.size.theme_preview;
    let zoom = width / t.size.previewed_window;
    let backdrop = ctx.backdrop.read(cx).miniature(zoom, cx);
    let drawn = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| backdrop.paint(bounds, window),
    );
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.xs)
        .child(caption(ThemeLabel::Preview.text(ctx.lang), t))
        .child(
            div()
                .relative()
                .flex()
                .w(width)
                .h(height)
                .overflow_hidden()
                .border(t.size.border)
                .border_color(t.color.border_strong)
                .bg(t.color.background)
                .child(drawn.absolute().inset_0().size_full())
                .child(sample(ctx)),
        )
}

/// A panel over the backdrop, which shows around it.
fn sample(ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let text = |label: ThemeLabel| div().child(label.text(ctx.lang));
    let button = text(ThemeLabel::SampleButton)
        .px(t.space.md)
        .py(t.space.hair)
        .rounded(t.radius.sm)
        .bg(t.color.solid)
        .text_color(t.color.on_solid);
    let accent = div()
        .size(t.size.dot)
        .rounded_full()
        .bg(t.color.accent)
        .flex_none();
    panel(t)
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .gap(t.space.xs)
        .m(t.space.x3l)
        .p(t.space.xl)
        .text_size(t.text.sm)
        .child(
            title_text(t.text.xl, t)
                .text_color(t.color.text)
                .child(ThemeLabel::SampleTitle.text(ctx.lang)),
        )
        .child(section_label(ThemeLabel::SampleSection.text(ctx.lang), t))
        .child(text(ThemeLabel::SampleBody).text_color(t.color.body))
        .child(text(ThemeLabel::SampleDetail).text_color(t.color.muted))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .child(button)
                .child(text(ThemeLabel::SampleLink).text_color(t.color.link))
                .child(accent),
        )
}
