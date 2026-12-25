//! F493: "Light" and "Dark" are what they were, to the bit.

mod frozen;

use disvoice_theme::{
    BuiltIn, Color, ColorKey, SectionFont, Shadow, Theme, TitleFont, format_outline,
};
use frozen::{FrozenBlob, FrozenShadow, FrozenTheme};

const BOTH: [(BuiltIn, &FrozenTheme); 2] = [
    (BuiltIn::Light, &frozen::light::THEME),
    (BuiltIn::Dark, &frozen::dark::THEME),
];

/// Color and opacity, compared by their bits: no tolerance.
fn bits(color: Color) -> (u32, u32) {
    (color.rgb.hex(), color.opacity.fraction().to_bits())
}

/// Whole number as the client writes it.
fn points(number: i32) -> u32 {
    (number as f32).to_bits()
}

fn color(theme: &Theme, name: &str) -> (u32, u32) {
    let key = ColorKey::ALL.into_iter().find(|key| key.name() == name);
    bits(theme.colors.get(key.unwrap_or_else(|| panic!("{name}"))))
}

#[test]
fn every_color_is_the_one_of_before() {
    for (built_in, frozen) in BOTH {
        let theme = built_in.theme().unwrap();
        // Two of them are set by no theme.
        assert_eq!(frozen.colors.len(), 47);
        for (name, rgb, alpha) in frozen.colors {
            match *name {
                "video" => assert_eq!((*rgb, *alpha), (0, 1.0)),
                "transparent" => assert_eq!(*alpha, 0.0),
                name => assert_eq!(
                    color(&theme, name),
                    (*rgb, alpha.to_bits()),
                    "{built_in:?} {name}"
                ),
            }
        }
    }
}

#[test]
fn the_tints_are_those_of_before() {
    for (built_in, frozen) in BOTH {
        let theme = built_in.theme().unwrap();
        let avatars = theme.avatars.named();
        let avatars = avatars.map(|(_, avatar)| (avatar.fill.hex(), avatar.ink.hex()));
        assert_eq!(avatars, frozen.tints, "{built_in:?}");
        // The color of a folder was the ink of its tint.
        let folders = theme.folders.named().map(|(_, color)| color.hex());
        assert_eq!(folders, frozen.tints.map(|(_, ink)| ink), "{built_in:?}");
    }
}

/// A key added by V1.13 gives what was drawn at its place before; the ring
/// of a priority speaker is the only difference there is.
#[test]
fn the_added_keys_show_what_was_there() {
    let same = [
        ("alert", "danger"),
        ("on_alert", "on_danger"),
        ("alert_text", "danger_text"),
        ("leave", "solid"),
        ("on_leave", "on_solid"),
        ("leave_border", "solid"),
        ("speaking_ring", "accent"),
        ("knob_off", "on_accent"),
    ];
    let priority = [0x2E3C82, 0xB7C3F5];
    for ((built_in, frozen), priority) in BOTH.into_iter().zip(priority) {
        let theme = built_in.theme().unwrap();
        for (added, before) in same {
            assert_eq!(color(&theme, added), color(&theme, before), "{added}");
        }
        assert_eq!(color(&theme, "priority_ring"), (priority, 1f32.to_bits()));
        // No bar next to the voice channel one is in.
        assert_eq!(color(&theme, "accent_edge").1, 0f32.to_bits());
        let known = |name: &str| frozen.colors.iter().any(|(known, ..)| *known == name);
        let added = ColorKey::ALL.into_iter().filter(|key| !known(key.name()));
        assert_eq!(added.count(), same.len() + 2, "{built_in:?}");
    }
}

fn same_shadow(shadow: &Shadow, frozen: &FrozenShadow) {
    assert_eq!(bits(shadow.color), (frozen.color, frozen.alpha.to_bits()));
    assert_eq!(points(shadow.y.get()), frozen.y.to_bits());
    assert_eq!(points(shadow.blur.get()), frozen.blur.to_bits());
    assert_eq!(points(shadow.spread.get()), frozen.spread.to_bits());
}

#[test]
fn the_shadows_are_those_of_before() {
    for (built_in, frozen) in BOTH {
        let theme = built_in.theme().unwrap();
        same_shadow(&theme.shadows.card, &frozen.card);
        same_shadow(&theme.shadows.floating, &frozen.floating);
        // Neither the panels nor who speaks had any.
        for none in [theme.shadows.panel, theme.shadows.speaking] {
            assert_eq!(none.color.opacity.get(), 0, "{built_in:?}");
        }
    }
}

#[test]
fn the_backdrop_is_the_one_of_before() {
    for (built_in, frozen) in BOTH {
        let backdrop = built_in.theme().unwrap().backdrop;
        assert_eq!(backdrop.grain, frozen.grain);
        assert_eq!(backdrop.blobs.len(), frozen.blobs.len());
        for (blob, before) in backdrop.blobs.iter().zip(&frozen.blobs) {
            same_blob(blob, before);
            assert_eq!(
                blob.opacity.fraction().to_bits(),
                frozen.blob_opacity.to_bits()
            );
            assert_eq!(points(blob.blur.get()), frozen.blob_blur.to_bits());
            assert_eq!(blob.drift.get(), 0);
        }
        // Nothing V1.13 adds shows.
        assert_eq!(backdrop.image, None);
        for absent in [
            backdrop.grid.color,
            backdrop.lines.color,
            backdrop.horizon.color,
            backdrop.vignette,
        ] {
            assert_eq!(absent.opacity.get(), 0, "{built_in:?}");
        }
    }
}

fn same_blob(blob: &disvoice_theme::Blob, before: &FrozenBlob) {
    assert_eq!(blob.anchor, before.anchor);
    assert_eq!(points(blob.x.get()), before.x.to_bits());
    assert_eq!(points(blob.y.get()), before.y.to_bits());
    assert_eq!(points(blob.width.get()), before.width.to_bits());
    assert_eq!(points(blob.height.get()), before.height.to_bits());
    for (stop, (at, rgb, alpha)) in blob.stops.get().iter().zip(before.stops) {
        assert_eq!(stop.at.fraction().to_bits(), at.to_bits());
        assert_eq!(bits(stop.color), (rgb, alpha.to_bits()));
    }
}

#[test]
fn the_titles_keep_their_font() {
    for (built_in, _) in BOTH {
        let fonts = built_in.theme().unwrap().fonts;
        assert_eq!(fonts.title, TitleFont::Geist);
        assert_eq!(fonts.section, SectionFont::Geist);
    }
}

/// The five themes are files of the format (F493), and only their names tell
/// them from imported ones.
#[test]
fn the_built_in_themes_read_like_imported_ones() {
    for built_in in BuiltIn::ALL {
        let theme = built_in.theme().unwrap();
        let name = format!("name = \"{}\"", theme.name);
        let renamed = built_in.source().replacen(&name, "name = \"Other\"", 1);
        let mut imported = Theme::parse(renamed.as_bytes()).unwrap();
        assert!(Theme::parse(built_in.source().as_bytes()).is_err());
        imported.name = theme.name.clone();
        assert_eq!(imported, theme);
    }
}

/// The number of the format goes with its keys and their bounds (F513): a
/// change here takes a new `FORMAT` and a new version of the protocol.
#[test]
fn the_keys_of_the_format_are_frozen_with_its_number() {
    assert_eq!(disvoice_theme::FORMAT, 1);
    assert_eq!(format_outline(), include_str!("frozen/format_1.txt"));
}
