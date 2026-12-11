//! Row drawn with labelled buttons, or with their icons only when the
//! labels do not fit (F263). Both versions of the whole row are measured
//! first, at their least width (title squeezed to nothing). Once the row's
//! width is known, it lays out the version that fits ([`ButtonsFit`],
//! decided by `client-core`) at that width: in the icon version, the room
//! freed by the labels goes back to the title. Everything happens in the
//! same frame: no measurement is carried from one frame to the next.

use std::panic::Location;

use disvoice_client_core::app::ButtonsFit;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Size, Style, Window, point, size,
};

/// Row with labelled buttons, or with their icons only.
pub(crate) struct Fit {
    labels: AnyElement,
    icons: AnyElement,
    /// Least width left to the title beside the labelled buttons.
    title_min: Pixels,
    /// Least sizes of the two versions, measured at layout.
    sizes: Option<(Size<Pixels>, Size<Pixels>)>,
    /// Version placed, then painted.
    shown: Option<ButtonsFit>,
}

/// `labels` while it fits with `title_min` left to its title, `icons`
/// otherwise. Both take the full width they are given: their ids must
/// differ, since both are laid out.
pub(crate) fn fit(labels: impl IntoElement, icons: impl IntoElement, title_min: Pixels) -> Fit {
    Fit {
        labels: labels.into_any_element(),
        icons: icons.into_any_element(),
        title_min,
        sizes: None,
        shown: None,
    }
}

impl IntoElement for Fit {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Fit {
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
        let least = size(AvailableSpace::MinContent, AvailableSpace::MaxContent);
        let labels = self.labels.layout_as_root(least, window, cx);
        let icons = self.icons.layout_as_root(least, window, cx);
        self.sizes = Some((labels, icons));
        let mut style = Style {
            flex_shrink: 0.,
            ..Style::default()
        };
        style.min_size.width = icons.width.into();
        style.size.height = labels.height.max(icons.height).into();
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
        let Some((labels, _)) = self.sizes else {
            return;
        };
        let shown = ButtonsFit::for_width(
            bounds.size.width.into(),
            labels.width.into(),
            self.title_min.into(),
        );
        let child = match shown {
            ButtonsFit::Labels => &mut self.labels,
            ButtonsFit::Icons => &mut self.icons,
        };
        let width = AvailableSpace::Definite(bounds.size.width);
        let laid = child.layout_as_root(size(width, AvailableSpace::MaxContent), window, cx);
        let top = bounds.top() + (bounds.size.height - laid.height) / 2.;
        child.prepaint_at(point(bounds.left(), top), window, cx);
        self.shown = Some(shown);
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
        match self.shown {
            Some(ButtonsFit::Labels) => self.labels.paint(window, cx),
            Some(ButtonsFit::Icons) => self.icons.paint(window, cx),
            None => {}
        }
    }
}
