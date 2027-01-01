//! Images of a backdrop: computed by `client-core` off the interface thread,
//! turned here into those of GPUI.

use std::sync::Arc;
use std::time::Instant;

use disvoice_client_core::app::{BlobImage, blob_images, grain_tile, vignette_image};
use disvoice_theme::{Grain, ImageTones};
use gpui::{RenderImage, Task};
use image::{Frame, RgbaImage};

use crate::theme::BackdropPaint;

/// A blob ready to stretch: its placement and its image.
#[derive(Clone)]
pub(super) struct Blob {
    pub(super) placement: BlobImage,
    pub(super) image: Arc<RenderImage>,
}

/// Grain tile of a scale factor.
struct Tile {
    scale: f32,
    /// `None` while it is computed.
    image: Option<Arc<RenderImage>>,
}

/// Images that do not depend on the screen.
#[derive(Clone, Default)]
pub(super) struct Fixtures {
    pub(super) blobs: Vec<Blob>,
    pub(super) vignette: Option<Arc<RenderImage>>,
}

impl Fixtures {
    /// Computes those of a theme.
    pub(super) fn compute(paint: &BackdropPaint) -> Self {
        let started = Instant::now();
        let blobs = blob_images(&paint.blobs).into_iter();
        let blobs = blobs.filter_map(|mut placement| {
            let bgra = std::mem::take(&mut placement.bgra);
            let image = render_image(placement.width, placement.height, bgra)?;
            Some(Blob { placement, image })
        });
        let blobs = blobs.collect();
        let vignette = vignette_image(paint.vignette)
            .and_then(|image| render_image(image.side, image.side, image.bgra));
        let elapsed = started.elapsed().as_millis();
        tracing::info!("backdrop images computed in {elapsed} ms");
        Self { blobs, vignette }
    }
}

/// Images of one theme.
#[derive(Default)]
pub(super) struct Prepared {
    /// `None` while they are computed.
    fixtures: Option<Fixtures>,
    /// One per scale factor already seen; none for a theme without grain.
    tiles: Vec<Tile>,
}

impl Prepared {
    /// Images that do not depend on the screen, once computed.
    pub(super) fn fixtures(&self) -> Option<&Fixtures> {
        self.fixtures.as_ref()
    }

    /// These images have been computed. A theme shown again meanwhile has them
    /// computed twice: the first stay, already drawn perhaps, and only what is
    /// kept here is given back to the atlas.
    pub(super) fn set_fixtures(&mut self, fixtures: Fixtures) {
        self.fixtures.get_or_insert(fixtures);
    }

    /// Grain tile of this scale factor, once computed.
    pub(super) fn tile(&self, scale: f32) -> Option<Arc<RenderImage>> {
        let mut tiles = self.tiles.iter();
        tiles.find(|tile| tile.scale == scale)?.image.clone()
    }

    /// Does the tile of this scale factor remain to be computed? It is then on
    /// its way: asked again, the answer is no.
    pub(super) fn wants_tile(&mut self, grain: Grain, scale: f32) -> bool {
        if grain == Grain::None || self.tiles.iter().any(|tile| tile.scale == scale) {
            return false;
        }
        self.tiles.push(Tile { scale, image: None });
        true
    }

    /// The tile of this scale factor has been computed; the first stays, as in
    /// [`Self::set_fixtures`].
    pub(super) fn set_tile(&mut self, scale: f32, image: Option<Arc<RenderImage>>) {
        let mut tiles = self.tiles.iter_mut();
        if let Some(tile) = tiles.find(|tile| tile.scale == scale) {
            tile.image = tile.image.take().or(image);
        }
    }

    /// Every image, once each, to give them back.
    pub(super) fn into_images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        let Fixtures { blobs, vignette } = self.fixtures.unwrap_or_default();
        let blobs = blobs.into_iter().map(|blob| blob.image);
        let tiles = self.tiles.into_iter().filter_map(|tile| tile.image);
        blobs.chain(vignette).chain(tiles)
    }
}

/// Background image of the applied theme (F502).
pub(super) enum Picture {
    /// Being decoded; dropping the task forgets its result.
    Decoding(Task<()>),
    /// With its lightest and darkest colors.
    Ready(Arc<RenderImage>, Option<ImageTones>),
    /// Damaged or too large: the theme applies without it.
    Refused,
}

impl Picture {
    /// The image, once decoded.
    pub(super) fn image(&self) -> Option<&Arc<RenderImage>> {
        match self {
            Self::Ready(image, _) => Some(image),
            Self::Decoding(_) | Self::Refused => None,
        }
    }

    /// Its tones, once decoded.
    pub(super) fn tones(&self) -> Option<ImageTones> {
        match self {
            Self::Ready(_, tones) => *tones,
            Self::Decoding(_) | Self::Refused => None,
        }
    }
}

/// Grain tile of a theme, as an image; `None` without grain.
pub(super) fn tile(paint: &BackdropPaint, scale: f32) -> Option<Arc<RenderImage>> {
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

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use disvoice_theme::BuiltIn;

    use super::*;

    fn paint(theme: BuiltIn) -> BackdropPaint {
        BackdropPaint::new(&theme.theme().unwrap())
    }

    fn prepared(paint: &BackdropPaint, scales: &[f32]) -> Prepared {
        let mut prepared = Prepared::default();
        prepared.set_fixtures(Fixtures::compute(paint));
        for scale in scales {
            if prepared.wants_tile(paint.grain, *scale) {
                prepared.set_tile(*scale, tile(paint, *scale));
            }
        }
        prepared
    }

    /// Everything drawn is given back, once each: blobs, vignette, and the
    /// tile of each scale factor.
    #[test]
    fn every_image_of_a_theme_is_given_back_once() {
        for (theme, expected) in [
            // Two blobs, two tiles.
            (BuiltIn::Light, 4),
            (BuiltIn::Dark, 4),
            (BuiltIn::Neon, 1),
            (BuiltIn::BlackAndRed, 2),
            (BuiltIn::LightLines, 1),
        ] {
            let images = prepared(&paint(theme), &[1.0, 2.0, 1.0]).into_images();
            let ids: Vec<_> = images.map(|image| image.id).collect();
            assert_eq!(ids.len(), expected, "{theme:?}");
            let distinct: HashSet<_> = ids.iter().map(|id| id.0).collect();
            assert_eq!(distinct.len(), expected, "{theme:?}");
        }
    }

    /// Computed twice (theme left then shown again at once), the images that
    /// may have been drawn are the ones given back.
    #[test]
    fn images_computed_twice_do_not_replace_the_first() {
        let paint = paint(BuiltIn::Dark);
        let mut prepared = prepared(&paint, &[2.0]);
        let ids = |prepared: &Prepared| {
            let blob = prepared.fixtures().map(|images| images.blobs[0].image.id);
            (blob, prepared.tile(2.0).map(|tile| tile.id))
        };
        let first = ids(&prepared);
        prepared.set_fixtures(Fixtures::compute(&paint));
        prepared.set_tile(2.0, tile(&paint, 2.0));
        assert!(first.0.is_some() && first.1.is_some());
        assert_eq!(ids(&prepared), first);
        assert_eq!(prepared.into_images().count(), 3);
    }

    #[test]
    fn a_tile_is_computed_once_per_scale() {
        let mut prepared = Prepared::default();
        assert!(!prepared.wants_tile(Grain::None, 2.0));
        assert!(prepared.wants_tile(Grain::Dark, 2.0));
        assert!(!prepared.wants_tile(Grain::Dark, 2.0), "on its way");
        assert!(prepared.tile(2.0).is_none());
        prepared.set_tile(2.0, tile(&paint(BuiltIn::Dark), 2.0));
        assert!(prepared.tile(2.0).is_some());
        assert!(prepared.tile(1.0).is_none());
        assert!(prepared.wants_tile(Grain::Dark, 1.0));
    }
}
