//! Themes and images of the tests, written by the tests themselves.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use disvoice_theme::BuiltIn;
use image::{DynamicImage, Rgb, RgbImage};

use super::import::{PreparedTheme, read_theme};
use crate::files::picture::tests::{jpeg, png};

/// "Neon" under this name, with this background image.
pub(crate) fn theme(name: &str, image: Option<&str>) -> String {
    let source = BuiltIn::Neon.source();
    let named = source.replace("name = \"Neon\"", &format!("name = \"{name}\""));
    assert_ne!(named, source);
    let Some(image) = image else {
        return named;
    };
    let table = format!(
        "[backdrop.image]\nfile = \"{image}\"\nveil = \"#0E0F13 90%\"\n\n[[backdrop.blobs]]"
    );
    let shown = named.replacen("[[backdrop.blobs]]", &table, 1);
    assert_ne!(shown, named);
    shown
}

/// Writes the theme `name`, and its image, in `dir`.
pub(crate) fn write(dir: &Path, name: &str, image: Option<&str>) -> PathBuf {
    if let Some(image) = image {
        std::fs::write(dir.join(image), plain_png(64, 36, [10, 20, 30])).unwrap();
    }
    let file = dir.join(format!("{name}.toml"));
    std::fs::write(&file, theme(name, image)).unwrap();
    file
}

/// The theme `name`, imported from a folder that is gone since.
pub(crate) fn prepared(name: &str, image: Option<&str>) -> Arc<PreparedTheme> {
    let dir = tempfile::tempdir().unwrap();
    Arc::new(read_theme(&write(dir.path(), name, image)).unwrap())
}

pub(crate) fn plain_png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb(color));
    png(&DynamicImage::ImageRgb8(image))
}

/// A small JPEG whose header announces other sides.
pub(crate) fn lying_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = jpeg(&RgbImage::new(8, 8));
    let frame = bytes.windows(2).position(|pair| pair == [0xFF, 0xC0]);
    let sides = frame.unwrap() + 5;
    bytes[sides..sides + 2].copy_from_slice(&height.to_be_bytes());
    bytes[sides + 2..sides + 4].copy_from_slice(&width.to_be_bytes());
    bytes
}
