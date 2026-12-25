//! Code that drew the backdrop before the themes became files (F493), copied
//! as it was with its tables: what it computes here, on this machine, is what
//! "Light" and "Dark" must keep giving to the byte. A copy of the code rather
//! than of its bytes: `exp` and `powf` may differ by a rounding between two
//! systems. Never to be updated.

#![allow(dead_code)]

pub mod blobs;
pub mod grain;

/// Light or dark appearance, which was all a backdrop depended on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Appearance {
    Light,
    Dark,
}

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
