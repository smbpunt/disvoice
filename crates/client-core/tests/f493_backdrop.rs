//! F493: the backdrop of "Light" and "Dark" is what it was before the themes
//! became files, to the byte. The reference is computed here by a frozen copy
//! of the code of before (`f493/`), and compared without any tolerance.

#![cfg(feature = "share")]

mod f493;

use disvoice_client_core::app::{blob_images, grain_tile};
use disvoice_theme::{BuiltIn, ColorKey};
use f493::Appearance;

const BOTH: [(BuiltIn, Appearance); 2] = [
    (BuiltIn::Light, Appearance::Light),
    (BuiltIn::Dark, Appearance::Dark),
];

/// Sizes of a window, in points, fractional ones included.
const WINDOWS: [(f32, f32); 4] = [
    (860.0, 600.0),
    (1100.0, 720.0),
    (1440.5, 900.25),
    (3840.0, 2160.0),
];

/// Scale factors of a screen.
const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// Index of the first byte that differs: a readable failure.
fn difference(bytes: &[u8], frozen: &[u8]) -> Option<usize> {
    if bytes.len() != frozen.len() {
        return Some(bytes.len().min(frozen.len()));
    }
    bytes.iter().zip(frozen).position(|(a, b)| a != b)
}

#[test]
fn the_blobs_have_the_same_bytes_as_before() {
    for (built_in, appearance) in BOTH {
        let images = blob_images(&built_in.theme().unwrap().backdrop.blobs);
        let frozen = f493::blobs::blob_images(appearance);
        assert_eq!(images.len(), 2);
        assert_eq!(images.len(), frozen.len());
        for (image, before) in images.iter().zip(&frozen) {
            assert_eq!((image.width, image.height), (before.width, before.height));
            assert!(before.bgra.iter().any(|byte| *byte != 0));
            assert_eq!(difference(&image.bgra, &before.bgra), None, "{built_in:?}");
        }
    }
}

#[test]
fn the_blobs_are_at_the_same_place_as_before() {
    let bits = |[x, y, width, height]: [f32; 4]| [x, y, width, height].map(f32::to_bits);
    for (built_in, appearance) in BOTH {
        let images = blob_images(&built_in.theme().unwrap().backdrop.blobs);
        let frozen = f493::blobs::blob_images(appearance);
        for (image, before) in images.iter().zip(&frozen) {
            for (width, height) in WINDOWS {
                for (now, then) in [
                    (image.rect(width, height), before.rect(width, height)),
                    (image.content(width, height), before.content(width, height)),
                ] {
                    assert_eq!(
                        bits([now.x, now.y, now.width, now.height]),
                        bits([then.x, then.y, then.width, then.height]),
                        "{built_in:?} {width} × {height}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_grain_has_the_same_bytes_as_before() {
    for (built_in, appearance) in BOTH {
        let theme = built_in.theme().unwrap();
        let background = theme.colors.get(ColorKey::Background).rgb;
        assert_eq!(background.hex(), f493::base_color(appearance));
        for scale in SCALES {
            let tile = grain_tile(theme.backdrop.grain, background, scale).unwrap();
            let before = f493::grain::grain_tile(appearance, scale);
            assert_eq!(tile.size, before.size);
            assert!(before.bgra.iter().any(|byte| *byte != 0));
            let difference = difference(&tile.bgra, &before.bgra);
            assert_eq!(difference, None, "{built_in:?} ×{scale}");
        }
    }
}
