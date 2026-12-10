//! Fond de la fenêtre (F157), calculé sans interface : couleur unie, deux
//! taches de dégradé et une tuile de grain, selon la piste B du prototype
//! T43 (`docs/v1.4/decisions.md`, « V1.4 — mesures du prototype »).
//!
//! Les taches sont calculées une fois par apparence, en basse résolution
//! (un texel tous les [`BLOB_STEP`] points), et l'interface les étire. La
//! tuile de grain a [`TILE`] pixels de l'écran de côté et se répète ; elle
//! dépend du facteur d'échelle, pas de la taille de la fenêtre. Tout est
//! rendu en BGRA à alpha droit, l'ordre qu'attend l'image de GPUI.

mod blobs;
mod grain;

pub use blobs::{BLOB_STEP, BlobImage, BlobRect, blob_images};
pub use grain::{GrainTile, TILE, TileSpan, grain_tile, tile_spans};

use super::interface_prefs::Appearance;

/// Couleur du fond uni (`#F6F5F2` en clair, `#101115` en sombre), en
/// `0xRRGGBB`.
pub fn base_color(appearance: Appearance) -> u32 {
    match appearance {
        Appearance::Light => 0xF6F5F2,
        Appearance::Dark => 0x101115,
    }
}

/// Composantes 0..1 d'une couleur `0xRRGGBB`, dans l'ordre R, V, B.
fn channels(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| ((color >> shift) & 0xff) as f32 / 255.0)
}

/// Octet d'une composante 0..1, arrondi.
fn to_byte(value: f32) -> u8 {
    // Borné à 0..255 avant la conversion : aucune troncature.
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}
