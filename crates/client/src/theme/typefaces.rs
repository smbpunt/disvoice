//! Fonts: those common to all the themes, and the two a theme chooses, of the
//! titles and of the section titles (F495). A theme names a font, never a
//! weight nor a size: each font has its own weight here.

use disvoice_theme::{SectionFont, TitleFont};
use gpui::FontWeight;

use crate::fonts::{FAMILY, MONO_FAMILY, SERIF_FAMILY};

/// Font families.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fonts {
    /// Interface font, embedded (F159).
    pub(crate) ui: &'static str,
    /// System monospace (fingerprints, logs).
    pub(crate) mono: &'static str,
    /// Message code (F192): Geist Mono, embedded. The italic of
    /// messages is that of Geist (`ui`), also embedded.
    pub(crate) code: &'static str,
    /// Titles of pages, windows and folders, name of the channel in the call
    /// view.
    pub(crate) title: Face,
    /// Section titles, in capitals.
    pub(crate) section: Face,
}

/// An embedded font at the weight it is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Face {
    pub(crate) family: &'static str,
    pub(crate) weight: FontWeight,
}

const GEIST: Face = Face {
    family: FAMILY,
    weight: FontWeight::SEMIBOLD,
};
const GEIST_MONO: Face = Face {
    family: MONO_FAMILY,
    weight: FontWeight::MEDIUM,
};
const INSTRUMENT_SERIF: Face = Face {
    family: SERIF_FAMILY,
    weight: FontWeight::NORMAL,
};

impl Fonts {
    pub(crate) fn new(fonts: &disvoice_theme::Fonts) -> Self {
        Self {
            ui: FAMILY,
            mono: MONO,
            code: MONO_FAMILY,
            title: match fonts.title {
                TitleFont::Geist => GEIST,
                TitleFont::GeistMono => GEIST_MONO,
                TitleFont::InstrumentSerif => INSTRUMENT_SERIF,
            },
            section: match fonts.section {
                SectionFont::Geist => GEIST,
                SectionFont::GeistMono => GEIST_MONO,
            },
        }
    }
}

/// System monospace: "Menlo" only exists on macOS.
#[cfg(target_os = "macos")]
const MONO: &str = "Menlo";
#[cfg(target_os = "windows")]
const MONO: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const MONO: &str = "DejaVu Sans Mono";
