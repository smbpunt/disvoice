//! Limits of the videos in the "Server" tab of the administration menu
//! (F470, F472, F473): a title per kind of video, then its dropdowns, on as
//! many lines as needed.

use disvoice_client_core::app::{LimitGroupView, VideoLimitsView};
use gpui::{Div, ParentElement as _, Styled as _, div};

use super::Ctx;
use super::select::select;
use super::widgets::section_label;

pub(crate) fn limits(view: &VideoLimitsView, ctx: &Ctx) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(ctx.theme.space.xl)
        .children(view.groups.iter().map(|part| group(part, ctx)))
}

fn group(view: &LimitGroupView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(section_label(&view.title, t))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(t.space.x2l)
                .children(view.selects.iter().map(|view| select(view, ctx))),
        )
}
