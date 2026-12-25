//! Backdrop of the main window (F157), in its own entity, laid
//! under everything else and drawn cached: it only redraws if the
//! theme, the size or the scale factor changes, never when the window is
//! idle. The pixels (blobs and grain tile) are computed by
//! `client-core` from the values of the theme (F493), off the interface
//! thread; here, we stretch and
//! repeat them (approach B of the T43 prototype, guidelines in `docs/v1.4/decisions.md`).
//!
//! - The images of a theme are computed once and kept: a
//!   `drop_image` only frees the atlas when its whole texture is empty, and
//!   a second `drop_image` of the same image can free a texture
//!   still in use (Metal). Nothing is therefore removed from the atlas.
//! - Those of the two themes of "System" are computed at launch: the system
//!   goes from one to the other without a flash.
//! - The grain tile depends on the scale factor: it is recomputed
//!   when it changes (window moved to another screen), and kept for
//!   each factor already seen. A size change recomputes nothing.

use std::sync::Arc;
use std::time::Instant;

use disvoice_client_core::app::{BlobImage, blob_images, grain_tile, tile_spans};
use disvoice_theme::Grain;
use gpui::{
    Bounds, ContentMask, Context, Corners, IntoElement, ParentElement as _, Pixels, Render,
    RenderImage, Styled as _, Subscription, Window, canvas, div, point, px, size,
};
use image::{Frame, RgbaImage};

use crate::theme::{self, ActiveTheme, BackdropPaint};

/// A blob ready to stretch: its placement and its image.
#[derive(Clone)]
struct Blob {
    placement: BlobImage,
    image: Arc<RenderImage>,
}

/// Grain tile of a scale factor.
struct Tile {
    scale: f32,
    /// `None` while it is computed.
    image: Option<Arc<RenderImage>>,
}

/// Images of one theme.
struct Prepared {
    paint: BackdropPaint,
    /// Empty while they are computed.
    blobs: Vec<Blob>,
    /// One per scale factor already seen; none for a theme without grain.
    tiles: Vec<Tile>,
}

/// Window backdrop.
pub(crate) struct Backdrop {
    /// Themes already seen; one keeps its place.
    prepared: Vec<Prepared>,
    /// Scale factor of the window.
    scale: f32,
    _subscriptions: [Subscription; 2],
}

impl Backdrop {
    /// Backdrop of the applied theme, those of `ahead` prepared after it.
    pub(crate) fn new(
        ahead: &[Arc<disvoice_theme::Theme>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = cx.observe_global::<ActiveTheme>(|this, cx| {
            this.prepare(theme::current(cx).backdrop.clone(), cx);
            cx.notify();
        });
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            this.follow_scale(window.scale_factor(), cx);
        });
        let mut this = Self {
            prepared: Vec::new(),
            scale: window.scale_factor(),
            _subscriptions: [theme, bounds],
        };
        this.prepare(theme::current(cx).backdrop.clone(), cx);
        for values in ahead {
            this.prepare(BackdropPaint::new(values), cx);
        }
        this
    }

    /// Scale factor of the window, on every change of its bounds:
    /// tiles are computed for a factor never seen yet.
    fn follow_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        for place in 0..self.prepared.len() {
            self.compute_tile(place, cx);
        }
        cx.notify();
    }

    /// Starts computing the images of a theme never seen yet.
    fn prepare(&mut self, paint: BackdropPaint, cx: &mut Context<Self>) {
        if self.prepared.iter().any(|known| known.paint == paint) {
            return;
        }
        let place = self.prepared.len();
        self.prepared.push(Prepared {
            paint,
            blobs: Vec::new(),
            tiles: Vec::new(),
        });
        self.compute_blobs(place, cx);
        self.compute_tile(place, cx);
    }

    /// Blobs of the theme at `place`, computed off the interface thread.
    fn compute_blobs(&self, place: usize, cx: &mut Context<Self>) {
        let Some(prepared) = self.prepared.get(place) else {
            return;
        };
        let paint = prepared.paint.clone();
        compute(
            move || blobs(&paint),
            move |this, blobs| {
                if let Some(prepared) = this.prepared.get_mut(place) {
                    prepared.blobs = blobs;
                }
            },
            cx,
        );
    }

    /// Grain tile of the theme at `place` for the current scale factor, unless
    /// it has no grain, or the tile is already known or on its way.
    fn compute_tile(&mut self, place: usize, cx: &mut Context<Self>) {
        let scale = self.scale;
        let Some(prepared) = self.prepared.get_mut(place) else {
            return;
        };
        if prepared.paint.grain == Grain::None
            || prepared.tiles.iter().any(|tile| tile.scale == scale)
        {
            return;
        }
        prepared.tiles.push(Tile { scale, image: None });
        let paint = prepared.paint.clone();
        compute(
            move || tile(&paint, scale),
            move |this, image| {
                let prepared = this.prepared.get_mut(place);
                let mut tiles = prepared.into_iter().flat_map(|known| &mut known.tiles);
                if let Some(tile) = tiles.find(|tile| tile.scale == scale) {
                    tile.image = image;
                }
            },
            cx,
        );
    }
}

/// Runs `work` off the interface thread, then gives its result to the
/// backdrop, which redraws.
fn compute<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    install: impl FnOnce(&mut Backdrop, T) + 'static,
    cx: &mut Context<Backdrop>,
) {
    cx.spawn(async move |this, cx| {
        let computed = cx.background_executor().spawn(async move { work() }).await;
        let installed = this.update(cx, |this, cx| {
            install(this, computed);
            cx.notify();
        });
        if installed.is_err() {
            tracing::debug!("backdrop closed before its images were computed");
        }
    })
    .detach();
}

/// Blobs of a theme, as images.
fn blobs(paint: &BackdropPaint) -> Vec<Blob> {
    let started = Instant::now();
    let images = blob_images(&paint.blobs);
    let elapsed = started.elapsed().as_millis();
    tracing::info!("backdrop blobs computed in {elapsed} ms");
    images
        .into_iter()
        .filter_map(|mut placement| {
            let bgra = std::mem::take(&mut placement.bgra);
            let image = render_image(placement.width, placement.height, bgra)?;
            Some(Blob { placement, image })
        })
        .collect()
}

/// Grain tile of a theme, as an image; `None` without grain.
fn tile(paint: &BackdropPaint, scale: f32) -> Option<Arc<RenderImage>> {
    let started = Instant::now();
    let tile = grain_tile(paint.grain, paint.background, scale)?;
    let elapsed = started.elapsed().as_millis();
    tracing::info!("backdrop grain (×{scale}) computed in {elapsed} ms");
    let side = u32::try_from(tile.size).ok()?;
    render_image(side, side, tile.bgra)
}

/// GPUI image of BGRA pixels; sizes that do not match are
/// a computation error, logged, and the element is missing from the backdrop.
fn render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    match RgbaImage::from_raw(width, height, bgra) {
        Some(image) => Some(Arc::new(RenderImage::new([Frame::new(image)]))),
        None => {
            tracing::warn!("backdrop image of {width} × {height} malformed, ignored");
            None
        }
    }
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let scale = self.scale;
        let mut known = self.prepared.iter();
        let (blobs, tile) = match known.find(|known| known.paint == theme.backdrop) {
            Some(known) => {
                let tile = known.tiles.iter().find(|tile| tile.scale == scale);
                let tile = tile.and_then(|tile| tile.image.clone());
                (known.blobs.clone(), tile)
            }
            None => (Vec::new(), None),
        };
        div()
            .size_full()
            .overflow_hidden()
            .bg(theme.color.background)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paint(bounds, &blobs, tile, scale, window),
                )
                .size_full(),
            )
    }
}

/// Blobs attached to the corners of `bounds`, then repeated grain.
fn paint(
    bounds: Bounds<Pixels>,
    blobs: &[Blob],
    tile: Option<Arc<RenderImage>>,
    scale: f32,
    window: &mut Window,
) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let at = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)))
    };
    for Blob { placement, image } in blobs {
        let rect = placement.rect(width, height);
        let content = placement.content(width, height);
        let mask = ContentMask {
            bounds: at(content.x, content.y, content.width, content.height),
        };
        let target = at(rect.x, rect.y, rect.width, rect.height);
        window.with_content_mask(Some(mask), |window| {
            draw(window, target, Arc::clone(image));
        });
    }
    let Some(tile) = tile else {
        return;
    };
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let columns = tile_spans(left, width, scale);
    for row in tile_spans(top, height, scale) {
        for column in &columns {
            let target = Bounds::new(
                point(px(column.start), px(row.start)),
                size(px(column.length), px(row.length)),
            );
            draw(window, target, Arc::clone(&tile));
        }
    }
}

fn draw(window: &mut Window, target: Bounds<Pixels>, image: Arc<RenderImage>) {
    if let Err(error) = window.paint_image(target, Corners::default(), image, 0, false) {
        tracing::warn!("backdrop not drawn: {error:#}");
    }
}
