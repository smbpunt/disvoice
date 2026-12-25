//! What the root draws, from back to front: the panels, then what covers
//! them.

use disvoice_client_core::app::{AppView, MainView};
use gpui::{AnyElement, App, Div, IntoElement as _, ParentElement as _, Styled as _, Window, div};

use crate::views::{self, Ctx};

/// Top row (F164, F220, F228), main part and call bar in voice (F166), with
/// a margin that shows the backdrop around the panels (F158), then what
/// goes on top: modal window, launcher of the shares, and the strip that
/// stands for the top row over them.
///
/// Under the settings page, opaque, the panels are not drawn at all; the
/// others have a scrim, which lets them through.
pub(crate) fn render(view: &AppView, ctx: &Ctx, window: &Window, cx: &App) -> Vec<AnyElement> {
    let panels = (!view.settings_page()).then(|| panels(view, ctx, window, cx).into_any_element());
    // Nothing on top: the call view then shows the watched share
    // image; the same rule ([`AppView::covered`]) removes it from there (F185).
    if !view.covered() {
        return panels.into_iter().collect();
    }
    let viewer = view
        .image_viewer()
        .map(|viewer| views::image_viewer::render(viewer, ctx, window, cx));
    let modal = view
        .modal
        .as_ref()
        .map(|modal| views::modals::render(modal, ctx, cx));
    let launcher = view
        .launcher
        .as_ref()
        .map(|launcher| views::launcher::render(launcher, ctx));
    // Over them all, the window still moves and keeps its buttons (F228).
    let frame = views::top_bar::frame(window, ctx.theme);
    [panels, viewer, modal, launcher, frame]
        .into_iter()
        .flatten()
        .collect()
}

/// Top row, title bar of the window (F228), then main part and call bar.
fn panels(view: &AppView, ctx: &Ctx, window: &Window, cx: &App) -> Div {
    let t = ctx.theme;
    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(t.space.md)
        .px(t.space.md)
        .pb(t.space.md)
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(views::main_area::render(view, ctx, cx)),
        )
        // In a server, the call bar is at the bottom of the center column,
        // aligned with the bottom of the channels and members (R1).
        .children(
            (!matches!(view.main, MainView::Server(_)))
                .then(|| views::call_bar::render(view, ctx))
                .flatten(),
        );
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(views::top_bar::render(view, ctx, window, cx))
        .child(body)
}
