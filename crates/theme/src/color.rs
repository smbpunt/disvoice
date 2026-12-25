//! Colors of a theme: `"#RRGGBB"` or `"#RRGGBB 72%"`.

/// Whole percentage, from 0 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Percent(u8);

impl Percent {
    /// 100 %.
    pub const FULL: Self = Self(100);

    /// `value` if it goes from 0 to 100.
    pub fn new(value: i64) -> Option<Self> {
        let value = u8::try_from(value).ok()?;
        (value <= 100).then_some(Self(value))
    }

    /// The number, from 0 to 100.
    pub fn get(self) -> u8 {
        self.0
    }

    /// The same between 0 and 1. The division is what makes 72 % exactly the
    /// `0.72` of a literal (F493).
    pub fn fraction(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    /// Reads `72%`, without sign nor leading zero.
    fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_suffix('%')?;
        let plain = digits.bytes().all(|byte| byte.is_ascii_digit());
        let padded = digits.len() > 1 && digits.starts_with('0');
        if !plain || padded {
            return None;
        }
        Self::new(digits.parse().ok()?)
    }
}

/// Opaque color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(u32);

impl Rgb {
    /// Color of the three components.
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self(u32::from_be_bytes([0, red, green, blue]))
    }

    /// The color as `0xRRGGBB`.
    pub const fn hex(self) -> u32 {
        self.0
    }

    /// Red, green and blue.
    pub fn components(self) -> [u8; 3] {
        let [_, red, green, blue] = self.0.to_be_bytes();
        [red, green, blue]
    }

    /// Reads `#RRGGBB`, in upper or lower case.
    fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Self)
    }
}

/// Color and its opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// The color, without its opacity.
    pub rgb: Rgb,
    /// Its opacity; 0 % draws nothing.
    pub opacity: Percent,
}

impl Color {
    /// Opaque color.
    pub const fn opaque(rgb: Rgb) -> Self {
        Self {
            rgb,
            opacity: Percent::FULL,
        }
    }

    /// Reads `#RRGGBB` or `#RRGGBB 72%`, with exactly one space.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.split_once(' ') {
            None => Rgb::parse(text).map(Self::opaque),
            Some((rgb, opacity)) => Some(Self {
                rgb: Rgb::parse(rgb)?,
                opacity: Percent::parse(opacity)?,
            }),
        }
    }

    /// Does it hide what is under it?
    pub fn is_opaque(self) -> bool {
        self.opacity == Percent::FULL
    }
}
