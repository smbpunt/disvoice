//! Videos watched in the call view (F185, F459, F461, F462): the small
//! webcams above (F481), then one empty place per video, or the reminder of the
//! one in fullscreen. Where each goes is the rule of `client-core`
//! ([`mosaic_layout`]), given the room this view gets. Nothing of a video is
//! drawn here: the places record their rectangle, and [`super::viewer`]
//! paints the pictures, their names and their buttons over them, without
//! redrawing this view on every frame.

use std::panic::Location;

use disvoice_client_core::app::{
    CallView, MosaicShape, MosaicSizes, MosaicView, TileRect, TileStage, TileView, mosaic_layout,
};
use disvoice_client_core::i18n::ViewerLabel;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Style, Styled as _,
    Window, div, point, px, relative, size,
};

use super::widgets::caption;
use super::{Ctx, call_row};
use crate::theme::Theme;

/// The row of the webcams, if there are some, then the places of the videos.
pub(crate) fn render(call: &CallView, mosaic: &MosaicView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let tiles = mosaic.tiles.iter().map(|tile| place(tile, ctx));
    let mine = mosaic.mine.as_ref().map(|tile| place(tile, ctx));
    div().flex().px(t.space.md).pb(t.space.md).child(Mosaic {
        row: call_row::render(call, ctx).map(IntoElement::into_any_element),
        tiles: tiles.map(IntoElement::into_any_element).collect(),
        mine: mine.map(IntoElement::into_any_element),
        shape: mosaic.shape,
        sizes: sizes(t),
    })
}

/// Lengths of the theme; that of the row, if any, is known once it is measured.
pub(super) fn sizes(t: &Theme) -> MosaicSizes {
    MosaicSizes {
        row: None,
        gap: t.space.md.into(),
        small_min: t.viewer.small_min.into(),
        small_max: t.viewer.small_max.into(),
    }
}

/// Place of a video: recorded to paint it there, with the reminder under its
/// buttons in fullscreen; nothing recorded under a window that covers the
/// main one (F467).
pub(super) fn place(tile: &TileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let video = tile.viewer.video;
    let place = div()
        .relative()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .bg(t.color.video);
    match tile.stage {
        TileStage::Video => place.child(ctx.video_places.marker(video)),
        TileStage::Fullscreen => place.child(ctx.video_places.marker(video)).child(
            caption(ViewerLabel::ShownFullscreen.text(ctx.lang), t).text_color(t.color.on_video),
        ),
        TileStage::Covered => place,
    }
}

/// Lays out its children by [`mosaic_layout`], in the room it gets.
struct Mosaic {
    /// `None`: nobody in it (F481).
    row: Option<AnyElement>,
    tiles: Vec<AnyElement>,
    /// My own share (F459).
    mine: Option<AnyElement>,
    shape: MosaicShape,
    sizes: MosaicSizes,
}

impl IntoElement for Mosaic {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Mosaic {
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
        let width = AvailableSpace::Definite(bounds.size.width);
        let free = size(width, AvailableSpace::MaxContent);
        self.sizes.row = self.row.as_mut().map(|row| {
            let laid = row.layout_as_root(free, window, cx);
            row.prepaint_at(bounds.origin, window, cx);
            laid.height.into()
        });
        let room = (bounds.size.width.into(), bounds.size.height.into());
        let layout = mosaic_layout(room, self.shape, self.sizes);
        let tiles = self.tiles.iter_mut().zip(layout.shares);
        for (tile, rect) in tiles.chain(self.mine.iter_mut().zip(layout.mine)) {
            let place = in_window(bounds, rect);
            tile.prepaint_as_root(place.origin, place.size.into(), window, cx);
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
        let row = self.row.iter_mut();
        for child in row.chain(&mut self.tiles).chain(&mut self.mine) {
            child.paint(window, cx);
        }
    }
}

/// Unit conversion: a rectangle of the mosaic, in window coordinates.
pub(super) fn in_window(room: Bounds<Pixels>, rect: TileRect) -> Bounds<Pixels> {
    Bounds::new(
        room.origin + point(px(rect.left), px(rect.top)),
        size(px(rect.width), px(rect.height)),
    )
}
