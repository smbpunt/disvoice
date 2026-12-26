//! Where each video is on screen in the main window (F185, F461). The views
//! of a panel only leave an empty place per video ([`VideoPlaces::marker`]),
//! which records its rectangle, and the part of it in sight, when it is
//! placed; the layer above ([`super::viewer`]) then paints each video there
//! ([`InPlace`]), in the same draw turn. Whatever shows a video in the main
//! window goes through this table.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::Location;
use std::rc::Rc;

use disvoice_client_core::app::VideoId;
use gpui::{
    AnyElement, App, Bounds, ContentMask, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, Pixels, Size, Style, Styled as _, Window, canvas,
};

/// Place of a video, in window coordinates.
#[derive(Clone)]
struct Place {
    bounds: Bounds<Pixels>,
    /// What the scrolled or clipped parents let see of it.
    visible: ContentMask<Pixels>,
}

/// The table, shared by the panel that fills it and the layer, which reads
/// it.
#[derive(Clone, Default)]
pub(crate) struct VideoPlaces(Rc<RefCell<HashMap<VideoId, Place>>>);

impl VideoPlaces {
    /// Forgets the places: the panel is redrawn, perhaps without them, or is no
    /// longer drawn. A replayed panel keeps its own.
    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// Empty place of `video`, of the full size of its parent, which records
    /// its rectangle when it is placed on screen.
    pub(crate) fn marker(&self, video: VideoId) -> impl IntoElement + use<> {
        let places = self.clone();
        canvas(
            move |bounds, window, _| {
                let visible = window.content_mask();
                let place = Place { bounds, visible };
                places.0.borrow_mut().insert(video, place);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Rectangle recorded for `video`.
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn at(&self, video: VideoId) -> Option<Bounds<Pixels>> {
        self.0.borrow().get(&video).map(|place| place.bounds)
    }

    /// Place of a video that is at least partly in sight.
    fn get(&self, video: VideoId) -> Option<Place> {
        let place = self.0.borrow().get(&video).cloned()?;
        let seen = place.bounds.intersects(&place.visible.bounds);
        seen.then_some(place)
    }
}

/// Draws a video at a size.
type Draw = Box<dyn FnOnce(Size<Pixels>) -> AnyElement>;

/// What `draw` gives, painted at the place of a video recorded in the same
/// draw turn (the panels are placed before the layer), or in the last one of a
/// panel replayed since. Without a recorded place
/// (call view not yet up to date), nothing is painted.
pub(crate) struct InPlace {
    video: VideoId,
    places: VideoPlaces,
    draw: Option<Draw>,
    child: Option<(ContentMask<Pixels>, AnyElement)>,
}

/// `draw` receives the size of the place of `video`.
pub(crate) fn in_place(
    video: VideoId,
    places: &VideoPlaces,
    draw: impl FnOnce(Size<Pixels>) -> AnyElement + 'static,
) -> InPlace {
    InPlace {
        video,
        places: places.clone(),
        draw: Some(Box::new(draw)),
        child: None,
    }
}

impl IntoElement for InPlace {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for InPlace {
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
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((place, draw)) = self.places.get(self.video).zip(self.draw.take()) else {
            return;
        };
        let Bounds { origin, size } = place.bounds;
        let mut child = draw(size);
        window.with_content_mask(Some(place.visible.clone()), |window| {
            child.prepaint_as_root(origin, size.into(), window, cx);
        });
        self.child = Some((place.visible, child));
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
        if let Some((visible, child)) = &mut self.child {
            window.with_content_mask(Some(visible.clone()), |window| child.paint(window, cx));
        }
    }
}
