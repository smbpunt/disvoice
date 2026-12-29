//! Embedded fonts (F159, F190, F192, F495), static TTF files under the SIL
//! Open Font License 1.1:
//! - Geist and Geist Mono, from the https://github.com/vercel/geist-font
//!   repository, text in `assets/fonts/OFL.txt`. Geist in weights 400, 500 and
//!   600, those used by the theme, and in italic 400 (without this file, GPUI
//!   draws the italic upright); Geist Mono in 400, for message code, and in
//!   500, for the titles of some themes;
//! - Instrument Serif in 400, for the titles of some themes, from Google Fonts
//!   (https://github.com/googlefonts/instrument-serif), text in
//!   `assets/fonts/OFL-InstrumentSerif.txt`.
//!
//! Embedded in the binary by `include_bytes!` and given to the GPUI text
//! system at launch: nothing is read from disk or downloaded.

use std::borrow::Cow;

use gpui::App;

/// Typographic family of the interface: upright weights and italic.
pub(crate) const FAMILY: &str = "Geist";

/// Typographic family of message code (F192).
pub(crate) const MONO_FAMILY: &str = "Geist Mono";

/// Typographic family of the serif titles (F495).
pub(crate) const SERIF_FAMILY: &str = "Instrument Serif";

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

/// Geist Mono, weight 500 (F495).
const MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/geist-mono-medium.ttf");

/// Instrument Serif, weight 400 (F495).
const SERIF: &[u8] = include_bytes!("../assets/fonts/instrument-serif-regular.ttf");

/// Gives the embedded fonts to GPUI. If refused: the interface keeps the
/// system font, and the refusal is logged.
pub(crate) fn load(cx: &App) {
    let fonts = FILES
        .iter()
        .chain([&ITALIC, &MONO, &MONO_MEDIUM, &SERIF])
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        tracing::warn!("embedded fonts refused, system font used instead: {error:#}");
    }
}

/// Width of a text of the interface as GPUI lays it, kerning aside: the client
/// has no rendering in tests, what must fit is measured with the real font.
#[cfg(test)]
pub(crate) fn width_of(text: &str, weight: gpui::FontWeight, size: gpui::Pixels) -> gpui::Pixels {
    let file = match weight {
        gpui::FontWeight::SEMIBOLD => FILES[2],
        gpui::FontWeight::MEDIUM => FILES[1],
        _ => FILES[0],
    };
    let face = ttf_parser::Face::parse(file, 0).expect("embedded font");
    let units = text.chars().map(|sign| {
        let glyph = face.glyph_index(sign).expect("sign of the font");
        f32::from(face.glyph_hor_advance(glyph).unwrap_or_default())
    });
    size * (units.sum::<f32>() / f32::from(face.units_per_em()))
}

#[cfg(test)]
mod tests {
    use disvoice_theme::{BuiltIn, SectionFont, TitleFont};
    use gpui::Pixels;

    use super::*;
    use crate::theme::{Face, Fonts, built_in};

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

    /// Every embedded file, by its family and weight.
    fn embedded() -> Vec<(String, u16, ttf_parser::Face<'static>)> {
        let files = FILES.into_iter().chain([ITALIC, MONO, MONO_MEDIUM, SERIF]);
        files
            .map(|bytes| {
                let (family, weight) = family_and_weight(bytes);
                let face = ttf_parser::Face::parse(bytes, 0).unwrap();
                (family.unwrap(), weight, face)
            })
            .collect()
    }

    /// The fonts a theme can name, at their sizes.
    fn title_faces() -> Vec<(Face, Vec<Pixels>)> {
        let theme = built_in(BuiltIn::Neon);
        let text = theme.text;
        let titles = vec![text.xl, text.title, text.call_title, text.display];
        let mut faces = Vec::new();
        for title in [
            TitleFont::Geist,
            TitleFont::GeistMono,
            TitleFont::InstrumentSerif,
        ] {
            let section = SectionFont::Geist;
            let fonts = Fonts::new(&disvoice_theme::Fonts { title, section });
            faces.push((fonts.title, titles.clone()));
        }
        for section in [SectionFont::Geist, SectionFont::GeistMono] {
            let title = TitleFont::Geist;
            let fonts = Fonts::new(&disvoice_theme::Fonts { title, section });
            faces.push((fonts.section, vec![text.caption]));
        }
        faces
    }

    /// F495: the font a theme names is embedded, at the very weight it is
    /// drawn with: GPUI never picks another one.
    #[test]
    fn every_font_of_a_theme_is_embedded_at_its_weight() {
        let embedded = embedded();
        for (face, _) in title_faces() {
            let known = embedded.iter().any(|(family, weight, _)| {
                family == face.family && f32::from(*weight) == face.weight.0
            });
            assert!(known, "{face:?}");
        }
    }

    /// Letters, accents and signs of a French text, in both cases.
    const FRENCH: &str = "abcdefghijklmnopqrstuvwxyzàâäæçéèêëîïôöœùûüÿ\
                          ABCDEFGHIJKLMNOPQRSTUVWXYZÀÂÄÆÇÉÈÊËÎÏÔÖŒÙÛÜŸ\
                          0123456789 .,;:!?…'’\"«»“”()-–—/&@#%+=°€\u{a0}";

    /// F495: no French sign falls back on another font.
    #[test]
    fn every_embedded_font_has_the_french_signs() {
        for (family, weight, face) in embedded() {
            let missing: String = FRENCH
                .chars()
                .filter(|sign| face.glyph_index(*sign).is_none())
                .collect();
            assert_eq!(missing, "", "{family} {weight}");
        }
    }

    /// F495: the height of a line comes from the size of the text alone (GPUI:
    /// `phi` times), and every sign holds in it, accents included. The line
    /// is centred on the ascent and the descent of the font, as GPUI does.
    #[test]
    fn no_sign_of_a_title_leaves_its_line() {
        let embedded = embedded();
        for (title, sizes) in title_faces() {
            let (_, _, face) = embedded
                .iter()
                .find(|(family, weight, _)| {
                    family == title.family && f32::from(*weight) == title.weight.0
                })
                .unwrap();
            let em = f32::from(face.units_per_em());
            for size in sizes.into_iter().map(f32::from) {
                let points = |units: i16| f32::from(units) * size / em;
                let line = (size * std::f32::consts::GOLDEN_RATIO).round();
                let (ascent, descent) = (points(face.ascender()), -points(face.descender()));
                let baseline = (line - ascent - descent) / 2. + ascent;
                for sign in FRENCH.chars() {
                    let glyph = face.glyph_index(sign).unwrap();
                    let Some(bounds) = face.glyph_bounding_box(glyph) else {
                        continue;
                    };
                    let (top, bottom) = (points(bounds.y_max), points(bounds.y_min));
                    assert!(baseline - top >= 0., "{title:?} {size} {sign}");
                    assert!(baseline - bottom <= line, "{title:?} {size} {sign}");
                }
            }
        }
    }
}
