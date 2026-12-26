//! Right column of a synced server (F183): the online members,
//! the pins list of the displayed chat (F218), the results of a search
//! (F222) or the queue of a voice channel (F528), depending on what the
//! model says.

use disvoice_client_core::i18n::PinsLabel;
use gpui::{AnyElement, Div, IntoElement as _, ParentElement as _, Styled as _};

use super::widgets::{panel, section_label};
use super::{Ctx, members, pins, queue, search_results};
use crate::panels::parts::Side;

/// Right column: title in capitals, then its content.
pub(crate) fn render(side: &Side, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let (title, body): (AnyElement, AnyElement) = match side {
        Side::Members(shown) => (
            section_label(&shown.title, t).into_any_element(),
            members::list(shown, ctx).into_any_element(),
        ),
        Side::Pins(shown) => (
            section_label(PinsLabel::Title.text(ctx.lang), t).into_any_element(),
            pins::list(shown, ctx).into_any_element(),
        ),
        Side::Search(shown) => (
            search_results::title(shown, ctx).into_any_element(),
            search_results::list(shown, ctx).into_any_element(),
        ),
        Side::Queue(shown) => (
            queue::title(shown, ctx).into_any_element(),
            queue::list(shown, ctx).into_any_element(),
        ),
    };
    panel(t)
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .w(t.size.members_column)
        .h_full()
        .flex_shrink_0()
        .p(t.space.x2l)
        .child(gpui::div().px(t.space.md).py(t.space.sm).child(title))
        .child(body)
}
