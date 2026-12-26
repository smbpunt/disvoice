//! Over the composer: a title searched for on YouTube, its results to choose
//! from (F517), or a launch on its way (F519). It takes room above the field
//! and floats over nothing. The titles come from YouTube and are drawn as they
//! are.

use disvoice_client_core::app::{LookupView, ResultView};
use disvoice_client_core::i18n::CommonLabel;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, InteractiveElement as _, MouseButton, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div,
};

use super::Ctx;
use super::composer::suggestion_colors;
use super::widgets::{caption, keep_focus, link, one_line, raised};
use crate::tooltip::Tooltip;

/// What is awaited, then the results.
pub(crate) fn render(view: &LookupView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let close = view.close.clone().map(|intent| {
        let label = CommonLabel::Close.text(ctx.lang);
        link("lookup-close", label, ctx.intents.on_click(intent), t).flex_none()
    });
    let heading = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(t.space.md)
        .px(t.space.md)
        .py(t.space.xs)
        .child(caption(view.text.clone(), t).flex_1().min_w_0().truncate())
        .children(close);
    let rows = view.results.iter().enumerate();
    raised(t)
        .flex()
        .flex_col()
        .p(t.space.xs)
        .rounded(t.radius.xl)
        // The field keeps the keyboard, which chooses too.
        .on_mouse_down(MouseButton::Left, keep_focus)
        .child(heading)
        .children(rows.map(|(rank, result)| row(rank, result, ctx)))
}

/// Title, then its channel and its length; a click launches it.
fn row(rank: usize, result: &ResultView, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let (background, text, hover) = suggestion_colors(result.selected, t);
    let details = one_line(result.details.clone())
        .text_size(t.text.xs)
        .opacity(t.opacity.hover);
    div()
        .id(SharedString::from(format!("lookup-result-{rank}")))
        .flex()
        .flex_col()
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .text_size(t.text.sm)
        .cursor_pointer()
        .text_color(text)
        .bg(background)
        .when_some(hover, |row, hover| row.hover(move |style| style.bg(hover)))
        .child(one_line(result.title.clone()))
        .child(details)
        .tooltip(Tooltip::text(result.title.clone()))
        .on_click(ctx.intents.on_click_here(result.intent.clone()))
}
