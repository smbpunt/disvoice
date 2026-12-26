//! A panel as high as its content, beside one that takes the rest of a
//! column. GPUI replays a view only at a size known before drawing it, and
//! the layout engine cannot measure one while it computes: here the width is
//! known first, then the panel says its height ([`Panel::height_for`]), then
//! both are laid out.

use std::panic::Location;

use gpui::{
    AnyElement, AnyView, App, Bounds, Element, ElementId, Entity, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Style, StyleRefinement, Styled as _, Window,
    point, relative, size,
};

use super::Panel;

/// Side of the column the fitted panel is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Top,
    Bottom,
}

/// The column, of the full size of its parent.
pub(crate) struct Fitted {
    panel: Entity<Panel>,
    edge: Edge,
    gap: Pixels,
    rest: AnyElement,
    view: AnyElement,
}

/// `panel` at the `edge` of its column, `gap` away from `rest`.
pub(crate) fn fitted(
    panel: &Entity<Panel>,
    edge: Edge,
    gap: Pixels,
    rest: impl IntoElement,
) -> Fitted {
    let style = StyleRefinement::default().size_full();
    Fitted {
        panel: panel.clone(),
        edge,
        gap,
        rest: rest.into_any_element(),
        view: AnyView::from(panel.clone())
            .cached(style)
            .into_any_element(),
    }
}

impl IntoElement for Fitted {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Fitted {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let width = bounds.size.width;
        let height = self
            .panel
            .update(cx, |panel, cx| panel.height_for(width, window, cx));
        let rest = (bounds.size.height - height - self.gap).max(Pixels::ZERO);
        let (panel_top, rest_top) = match self.edge {
            Edge::Top => (Pixels::ZERO, height + self.gap),
            Edge::Bottom => (rest + self.gap, Pixels::ZERO),
        };
        // In the order of the column, which is that of the clicks and of the
        // painting.
        let panel = (&mut self.view, panel_top, height);
        let rest = (&mut self.rest, rest_top, rest);
        let column = match self.edge {
            Edge::Top => [panel, rest],
            Edge::Bottom => [rest, panel],
        };
        for (element, top, height) in column {
            let origin = bounds.origin + point(Pixels::ZERO, top);
            element.prepaint_as_root(origin, size(width, height).into(), window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let column = match self.edge {
            Edge::Top => [&mut self.view, &mut self.rest],
            Edge::Bottom => [&mut self.rest, &mut self.view],
        };
        for element in column {
            element.paint(window, cx);
        }
    }
}
