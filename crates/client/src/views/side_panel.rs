//! Colonne de droite d'un serveur synchronisé (F183) : les membres en
//! ligne, la liste des épinglés du chat affiché (F218) ou les résultats
//! d'une recherche (F222), selon ce que dit le modèle.

use disvoice_client_core::app::{ServerView, SideView};
use disvoice_client_core::i18n::PinsLabel;
use gpui::{AnyElement, IntoElement, ParentElement as _, Styled as _};

use super::widgets::{panel, section_label};
use super::{Ctx, members, pins, search_results};

/// Colonne de droite : titre en capitales, puis son contenu.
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
