//! Themes and images of the tests, written by the tests themselves.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, BackgroundSize, ServerTheme, ThemeBackground, ThemeId,
    ThemeValues,
};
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

/// Sides of the images of the servers' themes.
pub(crate) const SIDES: (u32, u32) = (64, 36);

/// What a server says of an image of this weight.
pub(crate) fn announced(bytes: &[u8], format: BackgroundFormat) -> ThemeBackground {
    ThemeBackground {
        size: BackgroundSize::new(bytes.len() as u64).unwrap(),
        format,
        dimensions: BackgroundDimensions::new(SIDES.0.into(), SIDES.1.into()).unwrap(),
    }
}

/// Identifier of the theme `seed`.
pub(crate) fn theme_id(seed: u8) -> ThemeId {
    ThemeId::from_bytes([seed; 16])
}

/// The theme `seed` of a server, with this PNG of [`SIDES`] if any.
pub(crate) fn given(seed: u8, image: Option<&[u8]>) -> ServerTheme {
    let values = theme(&format!("Serveur {seed}"), image.map(|_| "fond.png"));
    ServerTheme {
        id: theme_id(seed),
        values: ThemeValues::new(values).unwrap(),
        background: image.map(|bytes| announced(bytes, BackgroundFormat::Png)),
    }
}

/// The same, all of whose colors are black: not a text of it can be read.
pub(crate) fn invisible(seed: u8, image: Option<&[u8]>) -> ServerTheme {
    let given = given(seed, image);
    let mut black = String::new();
    let mut rest = given.values.as_str();
    while let Some(at) = rest.find('#') {
        let (before, color) = rest.split_at(at);
        black.push_str(before);
        let digits = color.chars().skip(1).take_while(char::is_ascii_hexdigit);
        let digits = digits.count();
        black.push_str(if digits == 6 {
            "#000000"
        } else {
            &color[..=digits]
        });
        rest = &color[digits + 1..];
    }
    black.push_str(rest);
    ServerTheme {
        values: ThemeValues::new(black).unwrap(),
        ..given
    }
}
