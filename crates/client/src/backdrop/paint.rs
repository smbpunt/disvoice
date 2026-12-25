//! Drawing of the backdrop, from the bottom up: background image and its veil,
//! blobs, strokes, vignette, grain.
//!
//! GPUI draws all the rectangles of a layer before its images, whatever their
//! order, and orders the images among themselves by texture: only the strokes,
//! which are many and all rectangles, share a layer. One layer each would cost
//! 7 points of processor (T188), and everything in the same one would put the
//! veil under the image.

use std::sync::Arc;

use disvoice_client_core::app::{BlobRect, BlobShift, cover, stroke_width, strokes, tile_spans};
use gpui::{
    Background, Bounds, ContentMask, Corners, Hsla, Pixels, RenderImage, Window, fill,
    linear_color_stop, linear_gradient, point, px, size,
};

use super::images::{Blob, Fixtures};
use crate::theme::{BackdropPaint, HorizonPaint, StrokePaint};

/// Direction of a gradient from left to right, in degrees.
const RIGHTWARDS: f32 = 90.0;

/// All that is drawn over the solid background.
pub(crate) struct Drawing {
    pub(super) paint: BackdropPaint,
    pub(super) fixtures: Fixtures,
    /// Shift of each blob, in its order.
    pub(super) shifts: Vec<BlobShift>,
    pub(super) tile: Option<Arc<RenderImage>>,
    /// Background image, with its veil.
    pub(super) picture: Option<(Arc<RenderImage>, Hsla)>,
    pub(super) scale: f32,
    /// Size at which the window is drawn: 1, or less in the preview of a
    /// theme. The image and the vignette follow the space they have anyway;
    /// the strokes and the grain keep their step, they would only be a flat
    /// tint once shrunk.
    pub(super) zoom: f32,
}

/// Window to draw on.
struct Canvas<'a> {
    bounds: Bounds<Pixels>,
    /// Its size, in points.
    width: f32,
    height: f32,
    scale: f32,
    zoom: f32,
    window: &'a mut Window,
}

impl Drawing {
    pub(crate) fn paint(self, bounds: Bounds<Pixels>, window: &mut Window) {
        let mut canvas = Canvas {
            bounds,
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
            scale: self.scale,
            zoom: self.zoom,
            window,
        };
        if let Some((picture, veil)) = self.picture {
            canvas.picture(picture, veil);
        }
        for (rank, blob) in self.fixtures.blobs.iter().enumerate() {
            let shift = self.shifts.get(rank).copied().unwrap_or_default();
            canvas.blob(blob, shift);
        }
        canvas.strokes(&self.paint);
        if let Some(vignette) = self.fixtures.vignette {
            canvas.vignette(vignette);
        }
        if let Some(tile) = self.tile {
            canvas.grain(&tile);
        }
    }
}

impl Canvas<'_> {
    /// Rectangle given in points from the corner of the window.
    fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        let origin = self.bounds.origin + point(px(x), px(y));
        Bounds::new(origin, size(px(width), px(height)))
    }

    /// The same, given in the points of the whole window.
    fn shrunk(&self, x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        let zoom = self.zoom;
        self.at(x * zoom, y * zoom, width * zoom, height * zoom)
    }

    /// The image over the whole window, under its veil (F502).
    fn picture(&mut self, picture: Arc<RenderImage>, veil: Hsla) {
        let texels = picture.size(0);
        let side = |side: gpui::DevicePixels| u32::try_from(i32::from(side)).unwrap_or(1);
        let sides = (side(texels.width), side(texels.height));
        let BlobRect {
            x,
            y,
            width,
            height,
        } = cover(sides, (self.width, self.height));
        let target = self.at(x, y, width, height);
        self.clipped(self.bounds, target, picture);
        self.window.paint_quad(fill(self.bounds, veil));
    }

    fn blob(&mut self, Blob { placement, image }: &Blob, shift: BlobShift) {
        // In the points of the whole window, then shrunk.
        let (width, height) = (self.width / self.zoom, self.height / self.zoom);
        let rect = placement.rect(width, height);
        let content = placement.content(width, height);
        let (across, down) = shift.points(self.scale);
        let (x, y) = (content.x + across, content.y + down);
        let mask = self.shrunk(x, y, content.width, content.height);
        let (x, y) = shift.place((rect.x, rect.y), self.scale);
        let target = self.shrunk(x, y, rect.width, rect.height);
        self.clipped(mask, target, Arc::clone(image));
    }

    /// Lines, grid and horizon, in a single layer.
    fn strokes(&mut self, paint: &BackdropPaint) {
        let BackdropPaint {
            lines,
            grid,
            horizon,
            ..
        } = paint;
        if lines.is_none() && grid.is_none() && horizon.is_none() {
            return;
        }
        let (across, down) = (
            self.rows(lines.iter().chain(grid)),
            self.columns(grid.iter()),
        );
        let horizon = horizon.map(|horizon| self.horizon(horizon));
        let quads = across.into_iter().chain(down);
        let quads = quads.chain(horizon.into_iter().flatten());
        self.window.paint_layer(self.bounds, |window| {
            for (bounds, color) in quads {
                window.paint_quad(fill(bounds, color));
            }
        });
    }

    fn rows<'p>(
        &self,
        of: impl Iterator<Item = &'p StrokePaint>,
    ) -> Vec<(Bounds<Pixels>, Background)> {
        let thick = stroke_width(self.scale);
        of.flat_map(|StrokePaint { color, step }| {
            strokes(self.height, *step, self.scale)
                .map(|y| (self.at(0.0, y, self.width, thick), (*color).into()))
        })
        .collect()
    }

    fn columns<'p>(
        &self,
        of: impl Iterator<Item = &'p StrokePaint>,
    ) -> Vec<(Bounds<Pixels>, Background)> {
        let thick = stroke_width(self.scale);
        of.flat_map(|StrokePaint { color, step }| {
            strokes(self.width, *step, self.scale)
                .map(|x| (self.at(x, 0.0, thick, self.height), (*color).into()))
        })
        .collect()
    }

    /// The two halves of the horizon.
    fn horizon(&self, horizon: HorizonPaint) -> [(Bounds<Pixels>, Background); 2] {
        let HorizonPaint {
            color,
            faded,
            bottom,
        } = horizon;
        let thick = stroke_width(self.scale);
        let y = ((self.height - bottom * self.zoom) * self.scale).round() / self.scale - thick;
        let half = self.width / 2.0;
        let from = |start: Hsla, end: Hsla| {
            linear_gradient(
                RIGHTWARDS,
                linear_color_stop(start, 0.0),
                linear_color_stop(end, 1.0),
            )
        };
        [
            (self.at(0.0, y, half, thick), from(faded, color)),
            (self.at(half, y, half, thick), from(color, faded)),
        ]
    }

    /// Stretched over the window, and past its edges by the half texel that
    /// the atlas has no margin for.
    fn vignette(&mut self, vignette: Arc<RenderImage>) {
        let texels = i32::from(vignette.size(0).width) as f32;
        let ratio = texels / (texels - 1.0);
        let (width, height) = (self.width * ratio, self.height * ratio);
        let (x, y) = ((self.width - width) / 2.0, (self.height - height) / 2.0);
        self.clipped(self.bounds, self.at(x, y, width, height), vignette);
    }

    /// Grain, repeated.
    fn grain(&mut self, tile: &Arc<RenderImage>) {
        let origin = self.bounds.origin;
        let (left, top) = (f32::from(origin.x), f32::from(origin.y));
        let columns = tile_spans(left, self.width, self.scale);
        for row in tile_spans(top, self.height, self.scale) {
            for column in &columns {
                let target = Bounds::new(
                    point(px(column.start), px(row.start)),
                    size(px(column.length), px(row.length)),
                );
                draw(self.window, target, Arc::clone(tile));
            }
        }
    }

    /// Image of which only `mask` is shown.
    fn clipped(&mut self, mask: Bounds<Pixels>, target: Bounds<Pixels>, image: Arc<RenderImage>) {
        let mask = ContentMask { bounds: mask };
        self.window
            .with_content_mask(Some(mask), |window| draw(window, target, image));
    }
}

fn draw(window: &mut Window, target: Bounds<Pixels>, image: Arc<RenderImage>) {
    if let Err(error) = window.paint_image(target, Corners::default(), image, 0, false) {
        tracing::warn!("backdrop not drawn: {error:#}");
    }
}
