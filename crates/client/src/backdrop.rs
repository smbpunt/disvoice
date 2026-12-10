//! Backdrop of the main window (F157), in its own entity, laid
//! under everything else and drawn cached: it only redraws if the
//! theme, the size or the scale factor changes, never when the window is
//! idle. The pixels (blobs and grain tile) are computed by
//! `client-core`, off the interface thread; here, we stretch and
//! repeat them (approach B of the T43 prototype, guidelines in `docs/v1.4/decisions.md`).
//!
//! - The images of both themes are computed once and kept: a
//!   `drop_image` only frees the atlas when its whole texture is empty, and
//!   a second `drop_image` of the same image can free a texture
//!   still in use (Metal). Nothing is therefore removed from the atlas.
//! - The grain tile depends on the scale factor: it is recomputed
//!   when it changes (window moved to another screen), and kept for
//!   each factor already seen. A size change recomputes nothing.

use std::sync::Arc;
use std::time::Instant;

use disvoice_client_core::app::{Appearance, BlobImage, blob_images, grain_tile, tile_spans};
use gpui::{
    Bounds, ContentMask, Context, Corners, IntoElement, ParentElement as _, Pixels, Render,
    RenderImage, Styled as _, Subscription, Task, Window, canvas, div, point, px, size,
};
use image::{Frame, RgbaImage};

use crate::theme::{self, ActiveTheme};

/// One value per appearance.
struct PerTheme<T> {
    light: T,
    dark: T,
}

impl<T> PerTheme<T> {
    fn get(&self, appearance: Appearance) -> &T {
        match appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        }
    }
}

/// A blob ready to stretch: its placement and its image.
struct Blob {
    placement: BlobImage,
    image: Arc<RenderImage>,
}

/// Grain tiles of a scale factor.
struct Tiles {
    scale: f32,
    images: PerTheme<Option<Arc<RenderImage>>>,
}

/// Window backdrop.
pub(crate) struct Backdrop {
    blobs: Option<PerTheme<Vec<Blob>>>,
    /// Tiles of each scale factor already seen.
    tiles: Vec<Tiles>,
    /// Scale factor of the window.
    scale: f32,
    blobs_task: Option<Task<()>>,
    tiles_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl Backdrop {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = cx.observe_global::<ActiveTheme>(|_, cx| cx.notify());
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            this.follow_scale(window.scale_factor(), cx);
        });
        let mut this = Self {
            blobs: None,
            tiles: Vec::new(),
            scale: window.scale_factor(),
            blobs_task: None,
            tiles_task: None,
            _subscriptions: [theme, bounds],
        };
        this.blobs_task = Some(this.compute_blobs(cx));
        this.tiles_task = Some(this.compute_tiles(this.scale, cx));
        this
    }

    /// Scale factor of the window, on every change of its bounds:
    /// a tile is computed for a factor never seen yet.
    fn follow_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        if !self.tiles.iter().any(|tiles| tiles.scale == scale) {
            self.tiles_task = Some(self.compute_tiles(scale, cx));
        }
        cx.notify();
    }

    /// Blobs of both themes, computed off the interface thread.
    fn compute_blobs(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let computed = cx
                .background_executor()
                .spawn(async move {
                    PerTheme {
                        light: blobs(Appearance::Light),
                        dark: blobs(Appearance::Dark),
                    }
                })
                .await;
            tracing::info!(
                "backdrop blobs computed in {} ms",
                started.elapsed().as_millis()
            );
            let installed = this.update(cx, |this, cx| {
                this.blobs = Some(computed);
                cx.notify();
            });
            if installed.is_err() {
                tracing::debug!("backdrop closed before the blobs computation finished");
            }
        })
    }

    /// Grain tiles of both themes for a scale factor.
    fn compute_tiles(&self, scale: f32, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let images = cx
                .background_executor()
                .spawn(async move {
                    PerTheme {
                        light: tile(Appearance::Light, scale),
                        dark: tile(Appearance::Dark, scale),
                    }
                })
                .await;
            tracing::info!(
                "backdrop grain (×{scale}) computed in {} ms",
                started.elapsed().as_millis()
            );
            let installed = this.update(cx, |this, cx| {
                this.tiles.push(Tiles { scale, images });
                cx.notify();
            });
            if installed.is_err() {
                tracing::debug!("backdrop closed before the grain computation finished");
            }
        })
    }
}

/// Blobs of an appearance, as images.
fn blobs(appearance: Appearance) -> Vec<Blob> {
    blob_images(appearance)
        .into_iter()
        .filter_map(|mut placement| {
            let bgra = std::mem::take(&mut placement.bgra);
            let image = render_image(placement.width, placement.height, bgra)?;
            Some(Blob { placement, image })
        })
        .collect()
}

/// Grain tile of an appearance, as an image.
fn tile(appearance: Appearance, scale: f32) -> Option<Arc<RenderImage>> {
    let tile = grain_tile(appearance, scale);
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
        let appearance = theme.appearance;
        let blobs: Vec<(BlobImage, Arc<RenderImage>)> = self
            .blobs
            .as_ref()
            .map(|blobs| blobs.get(appearance))
            .into_iter()
            .flatten()
            .map(|blob| (blob.placement.clone(), Arc::clone(&blob.image)))
            .collect();
        let tile = self
            .tiles
            .iter()
            .find(|tiles| tiles.scale == self.scale)
            .and_then(|tiles| tiles.images.get(appearance).clone());
        let scale = self.scale;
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
    blobs: &[(BlobImage, Arc<RenderImage>)],
    tile: Option<Arc<RenderImage>>,
    scale: f32,
    window: &mut Window,
) {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let at = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)))
    };
    for (placement, image) in blobs {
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
