//! F490, F491, F495, F439: what sets the themes apart, and what they share.

use disvoice_client_core::app::Tint;
use disvoice_theme::BuiltIn;
use gpui::{Hsla, Rgba};

use super::{Theme, built_in};
use crate::fonts::{FAMILY, MONO_FAMILY, SERIF_FAMILY};

const NEW: [BuiltIn; 3] = [BuiltIn::Neon, BuiltIn::BlackAndRed, BuiltIn::LightLines];

/// F493: in "Light" and "Dark", each key a view now reads gives what it read
/// before at the same place; the ring of a priority speaker is the only
/// difference.
#[test]
fn the_split_keys_draw_what_was_there() {
    for name in [BuiltIn::Light, BuiltIn::Dark] {
        let c = built_in(name).color;
        for (now, before) in [
            (c.alert, c.danger),
            (c.on_alert, c.on_danger),
            (c.alert_text, c.danger_text),
            (c.leave, c.solid),
            (c.on_leave, c.on_solid),
            (c.leave_border, c.solid),
            (c.speaking_ring, c.accent),
            (c.knob_off, c.on_accent),
        ] {
            assert_eq!(now, before, "{name:?}");
        }
        assert_eq!(c.folders, c.tints.map(|tint| tint.ink), "{name:?}");
        assert_eq!(c.accent_edge.a, 0.0, "{name:?}");
        assert_ne!(c.priority_ring, c.accent, "{name:?}");
    }
}

/// F439, F491: the two rings differ in every theme.
#[test]
fn a_priority_speaker_has_a_ring_of_its_own() {
    for name in BuiltIn::ALL {
        let c = built_in(name).color;
        assert_ne!(c.speaking_ring, c.priority_ring, "{name:?}");
    }
}

fn is_orange(color: Hsla) -> bool {
    (20.0..45.0).contains(&(color.h * 360.0))
}

fn is_red(color: Hsla) -> bool {
    let hue = color.h * 360.0;
    !(10.0..=345.0).contains(&hue)
}

/// F491: in the new themes, an error never has the color of what deletes; in
/// "Black and Red", the first is orange, the second red.
#[test]
fn an_error_is_not_a_deletion() {
    for name in NEW {
        let c = built_in(name).color;
        assert_ne!(c.alert, c.danger, "{name:?}");
    }
    let c = built_in(BuiltIn::BlackAndRed).color;
    assert!(is_orange(c.alert) && is_orange(c.alert_text));
    assert!(is_red(c.danger) && is_red(c.danger_text));
}

/// Distance between the strongest and the weakest component: 0 for a pure grey.
fn spread(color: Hsla) -> f32 {
    let Rgba { r, g, b, .. } = color.into();
    r.max(g).max(b) - r.min(g).min(b)
}

/// F176, F491: grey initials and tiles, five folder colors all the same.
#[test]
fn the_new_themes_have_grey_initials_and_five_folder_colors() {
    for name in NEW {
        let c = built_in(name).color;
        let first = c.tint(Tint::Coral);
        assert!(spread(first.fill) < 0.1, "{name:?} {:?}", first.fill);
        assert!(spread(first.ink) < 0.1, "{name:?} {:?}", first.ink);
        for tint in Tint::ALL {
            assert_eq!(c.tint(tint), first, "{name:?}");
        }
    }
    for name in BuiltIn::ALL {
        let c = built_in(name).color;
        for (rank, tint) in Tint::ALL.into_iter().enumerate() {
            let others = Tint::ALL.into_iter().skip(rank + 1);
            for other in others {
                assert_ne!(c.folder(tint), c.folder(other), "{name:?}");
            }
        }
    }
}

/// F491: black around a video, whatever the theme says.
#[test]
fn the_surround_of_a_video_is_black_in_every_theme() {
    for name in BuiltIn::ALL {
        assert_eq!(built_in(name).color.video, gpui::black(), "{name:?}");
    }
}

/// F156, F490: sizes and shapes are the same in the five themes.
#[test]
fn a_theme_changes_no_size() {
    let sizes = |theme: Theme| {
        (
            (theme.text, theme.weight, theme.radius, theme.space),
            (theme.size, theme.opacity, theme.emoji, theme.search),
            (theme.viewer, theme.launcher, theme.pictures, theme.banner),
        )
    };
    let light = sizes(built_in(BuiltIn::Light));
    for name in BuiltIn::ALL {
        assert_eq!(sizes(built_in(name)), light, "{name:?}");
    }
}

/// F490: a halo in each new theme, none in "Light" and "Dark".
#[test]
fn only_the_new_themes_have_a_halo() {
    let halos = BuiltIn::ALL.map(|name| built_in(name).shadow.speaking.len());
    assert_eq!(halos, [0, 0, 1, 1, 1]);
}

/// F495: fonts of the titles, then of the section titles.
#[test]
fn each_theme_has_the_fonts_of_its_titles() {
    let fonts = BuiltIn::ALL.map(|name| {
        let font = built_in(name).font;
        assert_eq!(font.ui, FAMILY, "{name:?}");
        (font.title.family, font.section.family)
    });
    assert_eq!(
        fonts,
        [
            (FAMILY, FAMILY),
            (FAMILY, FAMILY),
            (FAMILY, MONO_FAMILY),
            (SERIF_FAMILY, FAMILY),
            (FAMILY, MONO_FAMILY),
        ]
    );
}
