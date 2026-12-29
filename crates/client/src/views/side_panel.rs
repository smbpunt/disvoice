//! Right column of a synced server (F183): the online members,
//! the pins list of the displayed chat (F218), the results
//! of a search (F222), the queue of a voice channel (F528) or the card of its
//! music (F527), depending on what the model says.

use disvoice_client_core::app::{ServerView, SideView};
use disvoice_client_core::i18n::PinsLabel;
use gpui::{AnyElement, IntoElement, ParentElement as _, Styled as _};

use super::widgets::{panel, section_label};
use super::{Ctx, members, music_card, pins, queue, search_results};

/// Right column: title in capitals, then its content.
pub(crate) fn render(server: &ServerView, ctx: &Ctx) -> impl IntoElement {
    let t = ctx.theme;
    let (title, body): (AnyElement, AnyElement) = match &server.side {
        SideView::Members => (
            section_label(&server.members.title, t).into_any_element(),
            members::list(&server.members, ctx).into_any_element(),
        ),
        SideView::Pins(shown) => (
            section_label(PinsLabel::Title.text(ctx.lang), t).into_any_element(),
            pins::list(shown, ctx).into_any_element(),
        ),
        SideView::Search(shown) => (
            search_results::title(shown, ctx).into_any_element(),
            search_results::list(shown, ctx).into_any_element(),
        ),
        SideView::Music(shown) => (
            music_card::header(shown, music_card::COLUMN, ctx).into_any_element(),
            music_card::in_column(shown, ctx).into_any_element(),
        ),
        SideView::Queue(shown) => (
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
