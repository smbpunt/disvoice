//! Embedded fonts (F159, F190, F192): Geist and Geist Mono,
//! release 1.9.2 of the https://github.com/vercel/geist-font repository
//! (static TTF files), SIL Open Font License 1.1, text in
//! `assets/fonts/OFL.txt`. Geist in weights 400, 500 and 600, those
//! used by the theme, and in italic 400 (without this file, GPUI draws
//! the italic upright); Geist Mono in 400, for message code.
//! Embedded in the binary by `include_bytes!` and given to the GPUI text
//! system at launch: nothing is read from disk or downloaded.

use std::borrow::Cow;

use gpui::App;

/// Typographic family of the interface: upright weights and italic.
pub(crate) const FAMILY: &str = "Geist";

/// Typographic family of message code (F192).
pub(crate) const MONO_FAMILY: &str = "Geist Mono";

/// Static TTF files of upright Geist, one weight each.
const FILES: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/geist-regular.ttf"),
    include_bytes!("../assets/fonts/geist-medium.ttf"),
    include_bytes!("../assets/fonts/geist-semibold.ttf"),
];

/// Geist italic, weight 400 (F190).
const ITALIC: &[u8] = include_bytes!("../assets/fonts/geist-italic.ttf");

/// Geist Mono, weight 400 (F192).
const MONO: &[u8] = include_bytes!("../assets/fonts/geist-mono-regular.ttf");

/// Gives the embedded fonts to GPUI. If refused: the interface keeps the
/// system font, and the refusal is logged.
pub(crate) fn load(cx: &App) {
    let fonts = FILES
        .iter()
        .chain([&ITALIC, &MONO])
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        tracing::warn!("Geist font refused, system font used instead: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read16(bytes: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
    }

    /// Start of a font table, from its directory.
    fn table(bytes: &[u8], tag: &[u8; 4]) -> Option<usize> {
        let tables = usize::from(read16(bytes, 4)?);
        (0..tables).find_map(|index| {
            let record = 12 + index * 16;
            (bytes.get(record..record + 4)? == tag).then(|| {
                let offset = bytes.get(record + 8..record + 12)?;
                Some(u32::from_be_bytes(offset.try_into().ok()?) as usize)
            })?
        })
    }

    /// Name `id` of table `name`, in its Windows version (platform 3,
    /// big-endian UTF-16).
    fn name(bytes: &[u8], id: u16) -> Option<String> {
        let start = table(bytes, b"name")?;
        let count = usize::from(read16(bytes, start + 2)?);
        let strings = start + usize::from(read16(bytes, start + 4)?);
        (0..count).find_map(|index| {
            let record = start + 6 + index * 12;
            let field = |at: usize| read16(bytes, record + at);
            if field(0)? != 3 || field(6)? != id {
                return None;
            }
            let at = strings + usize::from(field(10)?);
            let raw = bytes.get(at..at + usize::from(field(8)?))?;
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()
        })
    }

    /// Each file is a TrueType font whose typographic family
    /// (name 16, otherwise name 1) is the one the theme asks for, with its
    /// weight in the `OS/2` table (`usWeightClass`).
    #[test]
    fn embedded_files_are_the_three_geist_weights() {
        let weights: Vec<u16> = FILES
            .iter()
            .map(|bytes| {
                assert_eq!(&bytes[..4], &[0, 1, 0, 0], "TrueType header");
                let family = name(bytes, 16).or_else(|| name(bytes, 1));
                assert_eq!(family.as_deref(), Some(FAMILY), "typographic family");
                let os2 = table(bytes, b"OS/2").expect("OS/2 table");
                read16(bytes, os2 + 4).expect("usWeightClass")
            })
            .collect();
        assert_eq!(weights, [400, 500, 600]);
    }

    /// Typographic family (name 16, otherwise name 1) and weight of a file.
    fn family_and_weight(bytes: &[u8]) -> (Option<String>, u16) {
        assert_eq!(&bytes[..4], &[0, 1, 0, 0], "TrueType header");
        let family = name(bytes, 16).or_else(|| name(bytes, 1));
        let os2 = table(bytes, b"OS/2").expect("OS/2 table");
        (family, read16(bytes, os2 + 4).expect("usWeightClass"))
    }

    /// F190, F192: the italic is Geist at 400, marked italic
    /// (`fsSelection`, bit 0, of the `OS/2` table); the code is Geist Mono
    /// at 400, upright.
    #[test]
    fn italic_and_mono_files_are_the_expected_faces() {
        let italic_bit = |bytes: &[u8]| {
            let os2 = table(bytes, b"OS/2").expect("OS/2 table");
            read16(bytes, os2 + 62).expect("fsSelection") & 1 == 1
        };
        assert_eq!(family_and_weight(ITALIC), (Some(FAMILY.to_owned()), 400));
        assert!(italic_bit(ITALIC));
        assert_eq!(family_and_weight(MONO), (Some(MONO_FAMILY.to_owned()), 400));
        assert!(!italic_bit(MONO));
    }
}
