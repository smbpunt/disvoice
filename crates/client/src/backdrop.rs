//! Fond de la fenêtre principale (F157), dans son entité à part, posée
//! sous tout le reste et dessinée en cache : il ne se redessine que si le
//! thème, la taille ou le facteur d'échelle change, jamais fenêtre au
//! repos. Les pixels (taches et tuile de grain) sont calculés par
//! `client-core`, hors du fil de l'interface ; ici, on les étire et on les
//! répète (piste B du prototype T43, consignes de `docs/v1.4/decisions.md`).
//!
//! - Les images des deux thèmes sont calculées une fois et gardées : un
//!   `drop_image` ne libère l'atlas que quand toute sa texture est vide, et
//!   un second `drop_image` de la même image peut libérer une texture
//!   encore utilisée (Metal). Rien n'est donc retiré de l'atlas.
//! - La tuile de grain dépend du facteur d'échelle : elle est recalculée
//!   quand il change (fenêtre déplacée sur un autre écran), et gardée pour
//!   chaque facteur déjà vu. Un changement de taille ne recalcule rien.

use std::sync::Arc;
use std::time::Instant;

use disvoice_client_core::app::{Appearance, BlobImage, blob_images, grain_tile, tile_spans};
use gpui::{
    Bounds, ContentMask, Context, Corners, IntoElement, ParentElement as _, Pixels, Render,
    RenderImage, Styled as _, Subscription, Task, Window, canvas, div, point, px, size,
};
use image::{Frame, RgbaImage};

use crate::theme::{self, ActiveTheme};

/// Une valeur par apparence.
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

/// Une tache prête à étirer : son placement et son image.
struct Blob {
    placement: BlobImage,
    image: Arc<RenderImage>,
}

/// Tuiles de grain d'un facteur d'échelle.
struct Tiles {
    scale: f32,
    images: PerTheme<Option<Arc<RenderImage>>>,
}

/// Fond de la fenêtre.
pub(crate) struct Backdrop {
    blobs: Option<PerTheme<Vec<Blob>>>,
    /// Tuiles de chaque facteur d'échelle déjà vu.
    tiles: Vec<Tiles>,
    /// Facteur d'échelle de la fenêtre.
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

    /// Facteur d'échelle de la fenêtre, à chaque changement de ses bornes :
    /// une tuile est calculée pour un facteur encore jamais vu.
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

    /// Taches des deux thèmes, calculées hors du fil de l'interface.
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
                "taches du fond calculées en {} ms",
                started.elapsed().as_millis()
            );
            let installed = this.update(cx, |this, cx| {
                this.blobs = Some(computed);
                cx.notify();
            });
            if installed.is_err() {
                tracing::debug!("fond fermé avant la fin du calcul des taches");
            }
        })
    }

    /// Tuiles de grain des deux thèmes pour un facteur d'échelle.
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
                "grain du fond (×{scale}) calculé en {} ms",
                started.elapsed().as_millis()
            );
            let installed = this.update(cx, |this, cx| {
                this.tiles.push(Tiles { scale, images });
                cx.notify();
            });
            if installed.is_err() {
                tracing::debug!("fond fermé avant la fin du calcul du grain");
            }
        })
    }
}

/// Taches d'une apparence, en images.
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

/// Tuile de grain d'une apparence, en image.
fn tile(appearance: Appearance, scale: f32) -> Option<Arc<RenderImage>> {
    let tile = grain_tile(appearance, scale);
    let side = u32::try_from(tile.size).ok()?;
    render_image(side, side, tile.bgra)
}

/// Image GPUI de pixels BGRA ; des tailles qui ne correspondent pas sont
/// une erreur de calcul, journalisée, et l'élément manque au fond.
fn render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    match RgbaImage::from_raw(width, height, bgra) {
        Some(image) => Some(Arc::new(RenderImage::new([Frame::new(image)]))),
        None => {
            tracing::warn!("image du fond de {width} × {height} mal formée, ignorée");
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

/// Taches accrochées aux coins de `bounds`, puis grain répété.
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
        tracing::warn!("fond non dessiné : {error:#}");
    }
}
