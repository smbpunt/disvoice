//! Keys of the format, table by table, with their bounds: the reader finds
//! here what is expected, missing, unknown, or came with a later format.

use crate::key::ColorKey;
use crate::theme::{
    Anchor, BlobCount, BlobOffset, BlobSide, Blur, Drift, Grain, HorizonBottom, Named, PatternStep,
    SectionFont, ShadowSpread, ShadowY, StopCount, TitleFont, VEIL_MINIMUM,
};

/// Number of the format this version writes and reads. A key added, removed
/// or changed takes a new number, along with a new protocol version (F513).
pub const FORMAT: u32 = 1;

/// A key of a table.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeySpec {
    /// Its name.
    pub(crate) name: &'static str,
    /// Its value.
    pub(crate) kind: Kind,
    /// Can the file do without it?
    pub(crate) optional: bool,
    /// Format it came with.
    pub(crate) since: u32,
    /// Format it left with: read no more, but still allowed in an older file.
    pub(crate) removed_in: Option<u32>,
    /// Key of the same table whose value it takes in a file older than it: a
    /// text that of a text, a background that of a background (F513). Every
    /// key with a `since` above 1 has one.
    pub(crate) takes: Option<&'static str>,
}

/// Value of a key.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    /// Color, maybe translucent.
    Color,
    /// Color without opacity.
    Opaque,
    /// Color at least this opaque, in percent.
    Veil(u8),
    /// Whole number and its bounds.
    Integer((i32, i32)),
    /// One of these words.
    Choice(&'static [&'static str]),
    /// Name of the theme.
    Name,
    /// Name of the image file.
    ImageName,
    /// Table with its own keys.
    Table(&'static [KeySpec]),
    /// List of tables, and how many of them.
    Tables(&'static [KeySpec], (i32, i32)),
}

impl KeySpec {
    /// Required key of the first format.
    const fn new(name: &'static str, kind: Kind) -> Self {
        Self {
            name,
            kind,
            optional: false,
            since: 1,
            removed_in: None,
            takes: None,
        }
    }

    pub(crate) const fn color(name: &'static str) -> Self {
        Self::new(name, Kind::Color)
    }

    pub(crate) const fn opaque(name: &'static str) -> Self {
        Self::new(name, Kind::Opaque)
    }

    const fn integer(name: &'static str, bounds: (i32, i32)) -> Self {
        Self::new(name, Kind::Integer(bounds))
    }

    /// Does a file of this format have the key?
    pub(crate) fn is_in(&self, format: u32) -> bool {
        self.since <= format && self.removed_in.is_none_or(|removed| format < removed)
    }
}

/// `[colors]`: all the [`ColorKey`]s.
const COLORS: [KeySpec; ColorKey::ALL.len()] = {
    let mut specs = [KeySpec::color(""); ColorKey::ALL.len()];
    let mut rank = 0;
    while rank < specs.len() {
        specs[rank] = ColorKey::ALL[rank].spec();
        rank += 1;
    }
    specs
};

const AVATAR: [KeySpec; 2] = [KeySpec::opaque("fill"), KeySpec::opaque("ink")];

const AVATARS: [KeySpec; 5] = [
    KeySpec::new("coral", Kind::Table(&AVATAR)),
    KeySpec::new("periwinkle", Kind::Table(&AVATAR)),
    KeySpec::new("green", Kind::Table(&AVATAR)),
    KeySpec::new("sand", Kind::Table(&AVATAR)),
    KeySpec::new("violet", Kind::Table(&AVATAR)),
];

const FOLDERS: [KeySpec; 5] = [
    KeySpec::opaque("coral"),
    KeySpec::opaque("periwinkle"),
    KeySpec::opaque("green"),
    KeySpec::opaque("sand"),
    KeySpec::opaque("violet"),
];

const FONTS: [KeySpec; 2] = [
    KeySpec::new("title", Kind::Choice(TitleFont::NAMES)),
    KeySpec::new("section", Kind::Choice(SectionFont::NAMES)),
];

const SHADOW: [KeySpec; 4] = [
    KeySpec::color("color"),
    KeySpec::integer("y", ShadowY::BOUNDS),
    KeySpec::integer("blur", Blur::BOUNDS),
    KeySpec::integer("spread", ShadowSpread::BOUNDS),
];

const SHADOWS: [KeySpec; 4] = [
    KeySpec::new("panel", Kind::Table(&SHADOW)),
    KeySpec::new("card", Kind::Table(&SHADOW)),
    KeySpec::new("floating", Kind::Table(&SHADOW)),
    KeySpec::new("speaking", Kind::Table(&SHADOW)),
];

const PATTERN: [KeySpec; 2] = [
    KeySpec::color("color"),
    KeySpec::integer("step", PatternStep::BOUNDS),
];

const HORIZON: [KeySpec; 2] = [
    KeySpec::color("color"),
    KeySpec::integer("bottom", HorizonBottom::BOUNDS),
];

const STOP: [KeySpec; 2] = [KeySpec::color("color"), KeySpec::integer("at", (0, 100))];

const BLOB: [KeySpec; 9] = [
    KeySpec::new("anchor", Kind::Choice(Anchor::NAMES)),
    KeySpec::integer("x", BlobOffset::BOUNDS),
    KeySpec::integer("y", BlobOffset::BOUNDS),
    KeySpec::integer("width", BlobSide::BOUNDS),
    KeySpec::integer("height", BlobSide::BOUNDS),
    KeySpec::integer("opacity", (0, 100)),
    KeySpec::integer("blur", Blur::BOUNDS),
    KeySpec::integer("drift", Drift::BOUNDS),
    KeySpec::new("stops", Kind::Tables(&STOP, StopCount::BOUNDS)),
];

const IMAGE: [KeySpec; 2] = [
    KeySpec::new("file", Kind::ImageName),
    KeySpec::new("veil", Kind::Veil(VEIL_MINIMUM)),
];

const BACKDROP: [KeySpec; 7] = [
    KeySpec::new("grain", Kind::Choice(Grain::NAMES)),
    KeySpec::new("grid", Kind::Table(&PATTERN)),
    KeySpec::new("lines", Kind::Table(&PATTERN)),
    KeySpec::new("horizon", Kind::Table(&HORIZON)),
    KeySpec::color("vignette"),
    KeySpec::new("blobs", Kind::Tables(&BLOB, BlobCount::BOUNDS)),
    KeySpec {
        optional: true,
        ..KeySpec::new("image", Kind::Table(&IMAGE))
    },
];

/// The whole file.
pub(crate) const ROOT: [KeySpec; 8] = [
    KeySpec::integer("format", (1, FORMAT as i32)),
    KeySpec::new("name", Kind::Name),
    KeySpec::new("colors", Kind::Table(&COLORS)),
    KeySpec::new("avatars", Kind::Table(&AVATARS)),
    KeySpec::new("folders", Kind::Table(&FOLDERS)),
    KeySpec::new("fonts", Kind::Table(&FONTS)),
    KeySpec::new("shadows", Kind::Table(&SHADOWS)),
    KeySpec::new("backdrop", Kind::Table(&BACKDROP)),
];

/// Every key of the format in the order of the file, one per line, with what
/// it takes: `backdrop.grid.step: 4..200`. Two versions that give the same
/// text accept the same files, but for the rules on names.
pub fn format_outline() -> String {
    let mut out = String::new();
    outline(&ROOT, "", &mut out);
    out
}

fn outline(specs: &[KeySpec], parent: &str, out: &mut String) {
    for spec in specs.iter().filter(|spec| spec.removed_in.is_none()) {
        let path = format!("{parent}{}", spec.name);
        let optional = if spec.optional { " (optional)" } else { "" };
        let (value, keys) = match spec.kind {
            Kind::Color => ("color".to_owned(), None),
            Kind::Opaque => ("opaque color".to_owned(), None),
            Kind::Veil(minimum) => (format!("color, {minimum}% at least"), None),
            Kind::Integer((min, max)) => (format!("{min}..{max}"), None),
            Kind::Choice(names) => (names.join(" | "), None),
            Kind::Name => ("name of the theme".to_owned(), None),
            Kind::ImageName => ("name of a file".to_owned(), None),
            Kind::Table(keys) => ("table".to_owned(), Some(keys)),
            Kind::Tables(keys, (min, max)) => (format!("{min}..{max} tables"), Some(keys)),
        };
        out.push_str(&format!("{path}: {value}{optional}\n"));
        if let Some(keys) = keys {
            outline(keys, &format!("{path}."), out);
        }
    }
}
