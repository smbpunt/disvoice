//! Window background (F157), computed without an interface: solid color, two
//! gradient blobs and a grain tile, following track B of prototype
//! T43 (`docs/v1.4/decisions.md`, "V1.4 — prototype measurements").
//!
//! The blobs are computed once per appearance, at low resolution
//! (one texel every [`BLOB_STEP`] points), and the interface stretches them. The
//! grain tile is [`TILE`] screen pixels on a side and repeats; it
//! depends on the scale factor, not on the window size. Everything is
//! rendered in BGRA with straight alpha, the order GPUI's image expects.

mod blobs;
mod grain;

pub use blobs::{BLOB_STEP, BlobImage, BlobRect, blob_images};
pub use grain::{GrainTile, TILE, TileSpan, grain_tile, tile_spans};

use super::interface_prefs::Appearance;

/// Solid background color (`#F6F5F2` in light, `#101115` in dark), as
/// `0xRRGGBB`.
pub fn base_color(appearance: Appearance) -> u32 {
    match appearance {
        Appearance::Light => 0xF6F5F2,
        Appearance::Dark => 0x101115,
    }
}

/// Components 0..1 of a `0xRRGGBB` color, in R, G, B order.
fn channels(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as f32 / 255.0)
}

/// Byte of a 0..1 component, rounded.
fn to_byte(value: f32) -> u8 {
    // Bounded to 0..255 before the conversion: no truncation.
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
