//! Tables of the client before the themes became files (F493): types of the
//! frozen copies.

pub mod dark;
pub mod light;

use disvoice_theme::{Anchor, Grain};

/// Everything a theme of V1.12 was made of.
pub struct FrozenTheme {
    /// Name, `0xRRGGBB` and opacity.
    pub colors: &'static [(&'static str, u32, f32)],
    /// Background and ink of the five tints: coral, periwinkle, green, sand,
    /// violet.
    pub tints: [(u32, u32); 5],
    pub card: FrozenShadow,
    pub floating: FrozenShadow,
    pub blobs: [FrozenBlob; 2],
    pub blob_opacity: f32,
    pub blob_blur: f32,
    pub grain: Grain,
}

pub struct FrozenShadow {
    pub color: u32,
    pub alpha: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
}

pub struct FrozenBlob {
    pub anchor: Anchor,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Place, `0xRRGGBB` and opacity.
    pub stops: [(f32, u32, f32); 3],
}
