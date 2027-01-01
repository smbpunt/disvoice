//! Window background (F157), computed without an interface from the values
//! of a theme (F493): solid color, gradient blobs and a grain tile, following
//! track B of prototype T43 (`docs/v1.4/decisions.md`, "V1.4 — prototype
//! measurements").
//!
//! The blobs are computed once per theme, at low resolution
//! (one texel every [`BLOB_STEP`] points), and the interface stretches them. The
//! grain tile is [`TILE`] screen pixels on a side and repeats; it
//! depends on the scale factor, not on the window size. The rest (strokes,
//! vignette, image) is in `motifs`, the movement in `drift`. Everything is
//! rendered in BGRA with straight alpha, the order GPUI's image expects.

mod blobs;
mod drift;
mod grain;
mod motifs;
mod picture;
mod shelf;

pub use blobs::{BLOB_STEP, BlobImage, BlobRect, blob_images};
use disvoice_theme::Rgb;
pub(crate) use drift::drifts;
pub use drift::{BackdropDrift, BackdropScene, BlobShift};
pub use grain::{GrainTile, TILE, TileSpan, grain_tile, tile_spans};
pub use motifs::{VignetteImage, cover, stroke_width, strokes, vignette_image};
pub use picture::{BackdropPicture, frame_tones};
pub use shelf::Shelf;

/// Components 0..1 of a color, in R, G, B order.
fn channels(color: Rgb) -> [f32; 3] {
    color
        .components()
        .map(|component| f32::from(component) / 255.0)
}

/// Byte of a 0..1 component, rounded.
fn to_byte(value: f32) -> u8 {
    // Bounded to 0..255 before the conversion: no truncation.
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
