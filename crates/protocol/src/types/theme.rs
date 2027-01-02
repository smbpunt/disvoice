//! Theme of the server (F506, F507): its values, as bounded text, and what
//! is known of its background image.
//!
//! This crate carries the values without reading them: whether they make a
//! theme is said by `crates/theme`, on both sides.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_THEME_BACKGROUND_AREA, MAX_THEME_BACKGROUND_BYTES, MAX_THEME_BACKGROUND_PIXELS,
    MAX_THEME_BYTES,
};
use crate::error::ValidationError;
use crate::known::{Named, known_or_none};
use crate::types::binary::ThemeId;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::files::ImageFormat;

/// Values of a theme, the TOML file as its author wrote it: 1 to 16,384
/// bytes, without control characters other than line feed, carriage return
/// and tab. It fits in a 64 KiB frame, JSON escaping included. In JSON: a
/// string.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ThemeValues(String);

impl ThemeValues {
    /// Validates and builds the text.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        const FIELD: &str = "values";
        let value = value.into();
        if !(1..=MAX_THEME_BYTES).contains(&value.len()) {
            return Err(ValidationError::OutOfRange {
                field: FIELD,
                min: 1,
                max: MAX_THEME_BYTES as u64,
                actual: value.len() as u64,
            });
        }
        let refused = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
        if value.chars().any(refused) {
            return Err(ValidationError::ControlCharacter { field: FIELD });
        }
        Ok(Self(value))
    }

    /// Content of the text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the underlying string.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl TryFrom<String> for ThemeValues {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ThemeValues> for String {
    fn from(values: ThemeValues) -> Self {
        values.0
    }
}

impl fmt::Debug for ThemeValues {
    /// The weight only: a whole file has no place in a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ThemeValues({} bytes)", self.0.len())
    }
}

/// Rule for the size of a background image: 1 byte to 1 MiB (F502).
#[derive(Debug)]
pub enum BackgroundSizeRule {}
impl RangeRule for BackgroundSizeRule {
    const FIELD: &'static str = "background_size";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_THEME_BACKGROUND_BYTES;
}

/// Size of a background image, in bytes.
pub type BackgroundSize = BoundedInt<BackgroundSizeRule>;

/// Rule for the sides of a background image: 1 to 2,560 pixels (F502).
#[derive(Debug)]
pub enum BackgroundPixelsRule {}
impl RangeRule for BackgroundPixelsRule {
    const FIELD: &'static str = "background_pixels";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_THEME_BACKGROUND_PIXELS;
}

/// Width or height of a background image, in pixels.
pub type BackgroundPixels = BoundedInt<BackgroundPixelsRule>;

/// Width and height of a background image: each side within its bound, and
/// at most `MAX_THEME_BACKGROUND_AREA` pixels together, the most a client
/// draws. In JSON: `{"width":2560,"height":1440}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawDimensions")]
pub struct BackgroundDimensions {
    width: BackgroundPixels,
    height: BackgroundPixels,
}

#[derive(Deserialize)]
struct RawDimensions {
    width: BackgroundPixels,
    height: BackgroundPixels,
}

impl BackgroundDimensions {
    /// Validates and builds the dimensions.
    pub fn new(width: u64, height: u64) -> Result<Self, ValidationError> {
        Self::of_sides(
            BackgroundPixels::new(width)?,
            BackgroundPixels::new(height)?,
        )
    }

    fn of_sides(
        width: BackgroundPixels,
        height: BackgroundPixels,
    ) -> Result<Self, ValidationError> {
        // Cannot overflow: both sides are bounded.
        let area = width.get() * height.get();
        if area > MAX_THEME_BACKGROUND_AREA {
            return Err(ValidationError::OutOfRange {
                field: "background_area",
                min: 1,
                max: MAX_THEME_BACKGROUND_AREA,
                actual: area,
            });
        }
        Ok(Self { width, height })
    }

    /// Width.
    pub fn width(self) -> BackgroundPixels {
        self.width
    }

    /// Height.
    pub fn height(self) -> BackgroundPixels {
        self.height
    }
}

impl TryFrom<RawDimensions> for BackgroundDimensions {
    type Error = ValidationError;
    fn try_from(raw: RawDimensions) -> Result<Self, Self::Error> {
        Self::of_sides(raw.width, raw.height)
    }
}

/// Format of a background image, once prepared by the client of the admin.
/// In JSON: `"png"` or `"jpeg"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
}

impl From<BackgroundFormat> for ImageFormat {
    fn from(format: BackgroundFormat) -> Self {
        match format {
            BackgroundFormat::Png => ImageFormat::Png,
            BackgroundFormat::Jpeg => ImageFormat::Jpeg,
        }
    }
}

impl TryFrom<ImageFormat> for BackgroundFormat {
    type Error = ValidationError;
    fn try_from(format: ImageFormat) -> Result<Self, Self::Error> {
        match format {
            ImageFormat::Png => Ok(BackgroundFormat::Png),
            ImageFormat::Jpeg => Ok(BackgroundFormat::Jpeg),
            ImageFormat::Webp | ImageFormat::Gif => {
                Err(ValidationError::Inconsistent { field: "format" })
            }
        }
    }
}

/// Background image of the theme of the server, downloaded over HTTP under
/// the identifier of the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeBackground {
    /// Size.
    pub size: BackgroundSize,
    /// Format.
    pub format: BackgroundFormat,
    /// Width and height, written beside the other fields.
    #[serde(flatten)]
    pub dimensions: BackgroundDimensions,
}

impl Named for ThemeBackground {
    type Word = BackgroundFormat;
    const AT: &'static str = "/format";
}

/// Theme of the server. The client checks its values again before applying
/// them (F507).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerTheme {
    /// Identifier.
    pub id: ThemeId,
    /// Values.
    pub values: ThemeValues,
    /// Background image; `null`: none. The field is required. One in a format
    /// that this version does not know is left out.
    #[serde(deserialize_with = "known_or_none")]
    pub background: Option<ThemeBackground>,
}
