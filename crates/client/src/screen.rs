//! Where the panels are in the window, and what covers them.

use disvoice_client_core::app::AppView;
use gpui::{
    AnyElement, AnyView, App, Div, IntoElement as _, ParentElement as _, StyleRefinement,
    Styled as _, Window, div,
};

use crate::panels::parts::Cover;
use crate::panels::{Edge, PanelKind, Panels, Presence, fitted};
use crate::theme::Theme;
use crate::views::window_controls::REPLAYED;
use crate::views::{self, Ctx};

/// Top row (F164, F220, F228), main part and call bar in voice (F166), with
/// a margin that shows the backdrop around the panels (F158), then what
/// goes on top.
///
/// Under the settings page, opaque, the panels are not drawn at all; the
/// others have a scrim, which lets them through.
pub(crate) fn render(
    view: &AppView,
    panels: &Panels,
    window: &Window,
    t: &Theme,
) -> Vec<AnyElement> {
    let layout = Layout { view, panels, t };
    let main = (!view.settings_page()).then(|| layout.main().into_any_element());
    let over = StyleRefinement::default().absolute().inset_0().size_full();
    let cover = layout.cached(PanelKind::Cover, over);
    // Over what covers the panels, the window still moves and keeps its
    // buttons (F228); never in a replayed view, as [`Layout::top_bar`].
    let frame = cover
        .is_some()
        .then(|| views::top_bar::frame(window, t))
        .flatten();
    main.into_iter()
        .chain(cover.map(gpui::IntoElement::into_any_element))
        .chain(frame)
        .collect()
}

struct Layout<'a> {
    view: &'a AppView,
    panels: &'a Panels,
    t: &'a Theme,
}

impl Layout<'_> {
    /// The panel, replayed as long as it does not change, if it is there.
    fn cached(&self, kind: PanelKind, style: StyleRefinement) -> Option<AnyView> {
        let drawn = kind.presence(self.view) == Presence::Drawn;
        drawn.then(|| AnyView::from(self.panels.get(kind).clone()).cached(style))
    }

    /// The top row, which carries the gestures and the buttons of the window:
    /// drawn every time where they do not outlive a replay.
    fn top_bar(&self) -> AnyElement {
        let height = views::top_bar::height(self.t);
        if REPLAYED {
            let style = StyleRefinement::default().w_full().h(height).flex_none();
            let bar = self.cached(PanelKind::TopBar, style);
            return div().flex_none().children(bar).into_any_element();
        }
        let bar = self.panels.get(PanelKind::TopBar).clone();
        div()
            .w_full()
            .h(height)
            .flex_none()
            .child(bar)
            .into_any_element()
    }

    /// Top row, title bar of the window (F228), then main part and call bar.
    fn main(&self) -> Div {
        let space = self.t.space.md;
        let style = StyleRefinement::default;
        let side = style().h_full().flex_none();
        let columns = div()
            .flex()
            .size_full()
            .gap(space)
            .children(self.cached(
                PanelKind::Channels,
                side.clone().w(self.t.size.channels_column),
            ))
            // In a server, the call bar is at the bottom of the center column,
            // aligned with the bottom of the channels and members (R1).
            .child(div().flex_1().min_w_0().h_full().child(self.beside(
                PanelKind::CallBar,
                Edge::Bottom,
                self.center(),
            )))
            .children(self.cached(PanelKind::Side, side.w(self.t.size.members_column)));
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.top_bar())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(space)
                    .pb(space)
                    .child(self.beside(PanelKind::Notices, Edge::Top, columns.into_any_element())),
            )
    }

    fn center(&self) -> AnyElement {
        let center = self.cached(PanelKind::Center, StyleRefinement::default().size_full());
        div().size_full().children(center).into_any_element()
    }

    /// `rest`, and at the `edge` of its column the panel as high as its
    /// content, if it is there.
    fn beside(&self, kind: PanelKind, edge: Edge, rest: AnyElement) -> AnyElement {
        if kind.presence(self.view) != Presence::Drawn {
            return rest;
        }
        fitted(self.panels.get(kind), edge, self.t.space.md, rest).into_any_element()
    }
}

/// What goes on top: image viewer, modal window, launcher of the shares.
pub(crate) fn cover(shown: &Cover, ctx: &Ctx, window: &Window, cx: &App) -> Div {
    let viewer = shown
        .viewer
        .map(|viewer| views::image_viewer::render(viewer, ctx, window, cx));
    let modal = shown
        .modal
        .map(|modal| views::modals::render(modal, ctx, cx));
    let launcher = shown
        .launcher
        .map(|launcher| views::launcher::render(launcher, ctx));
    div()
        .relative()
        .size_full()
        .children([viewer, modal, launcher].into_iter().flatten())
}
