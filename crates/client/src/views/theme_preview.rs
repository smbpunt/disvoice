//! Preview of the theme (F494): its backdrop, image included, and a sample of
//! what the client draws over it. The theme chosen applies at once: the
//! preview is that of the applied theme, whose backdrop the settings page
//! hides. An admin also previews a theme before it is given to their server
//! (F506): it is drawn with its own values, and applies nowhere.

use disvoice_client_core::app::ThemePreviewView;
use disvoice_client_core::i18n::{Lang, ThemeLabel};
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, canvas, div};

use super::Ctx;
use super::widgets::{caption, panel, section_label, title_text};
use crate::backdrop::Drawing;
use crate::theme::Theme;

pub(crate) fn render(ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let backdrop = ctx.backdrop.read(cx).miniature(zoom(t), cx);
    let title = ThemeLabel::Preview.text(ctx.lang);
    framed(title.into(), backdrop, t, ctx)
}

/// Preview of a theme that is not the applied one, once its images are ready.
pub(crate) fn render_other(preview: &ThemePreviewView, ctx: &Ctx, cx: &App) -> Div {
    let theme = Theme::new(&preview.theme);
    let backdrop =
        ctx.backdrop
            .read(cx)
            .still(&theme.backdrop, preview.picture.as_ref(), zoom(ctx.theme));
    framed(preview.title.clone().into(), backdrop, &theme, ctx)
}

fn zoom(t: &Theme) -> f32 {
    t.size.theme_preview.0 / t.size.previewed_window
}

/// The sample and its backdrop drawn with `previewed`; the frame around them
/// belongs to the window.
fn framed(title: SharedString, backdrop: Drawing, previewed: &Theme, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let (width, height) = t.size.theme_preview;
    let drawn = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| backdrop.paint(bounds, window),
    );
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(t.space.xs)
        .child(caption(title, t))
        .child(
            div()
                .relative()
                .flex()
                .w(width)
                .h(height)
                .overflow_hidden()
                .border(t.size.border)
                .border_color(t.color.border_strong)
                .bg(previewed.color.background)
                .child(drawn.absolute().inset_0().size_full())
                .child(sample(previewed, ctx.lang)),
        )
}

/// A panel over the backdrop, which shows around it.
fn sample(t: &Theme, lang: Lang) -> Div {
    let text = |label: ThemeLabel| div().child(label.text(lang));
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
                .child(ThemeLabel::SampleTitle.text(lang)),
        )
        .child(section_label(ThemeLabel::SampleSection.text(lang), t))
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
