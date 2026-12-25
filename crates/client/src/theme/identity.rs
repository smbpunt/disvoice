//! F493: what the views draw with in "Light" and "Dark" is, to the bit, what
//! the tables of the client gave before the themes became files. The frozen
//! copy of these tables is that of `disvoice-theme`; the conversions below are
//! those of the code of before.

use std::sync::Arc;

use disvoice_theme::BuiltIn;
use gpui::{BoxShadow, Hsla, Pixels, Rgba};

use super::{ActiveTheme, Colors, Shadows, Theme, built_in};
use frozen::{FrozenShadow, FrozenTheme};

/// Also holds what the other tests of the crate compare.
#[allow(dead_code)]
#[path = "../../../theme/tests/frozen/mod.rs"]
mod frozen;

const BOTH: [(BuiltIn, &FrozenTheme); 2] = [
    (BuiltIn::Light, &frozen::light::THEME),
    (BuiltIn::Dark, &frozen::dark::THEME),
];

/// `alpha(color, a)` of before.
fn converted(color: u32, a: f32) -> Hsla {
    let [_, r, g, b] = color.to_be_bytes().map(|byte| f32::from(byte) / 255.0);
    Rgba { r, g, b, a }.into()
}

/// The four components by their bits: no tolerance.
fn bits(color: Hsla) -> [u32; 4] {
    [color.h, color.s, color.l, color.a].map(f32::to_bits)
}

/// Every color of before, by its name.
fn named(c: &Colors) -> [(&'static str, Hsla); 47] {
    [
        ("background", c.background),
        ("panel", c.panel),
        ("card", c.card),
        ("raised", c.raised),
        ("field", c.field),
        ("hover", c.hover),
        ("selected", c.selected),
        ("overlay", c.overlay),
        ("border", c.border),
        ("border_strong", c.border_strong),
        ("divider", c.divider),
        ("text", c.text),
        ("body", c.body),
        ("secondary", c.secondary),
        ("muted", c.muted),
        ("faint", c.faint),
        ("placeholder", c.placeholder),
        ("solid", c.solid),
        ("on_solid", c.on_solid),
        ("accent", c.accent),
        ("on_accent", c.on_accent),
        ("accent_soft", c.accent_soft),
        ("accent_ink", c.accent_ink),
        ("accent_text", c.accent_text),
        ("mention", c.mention),
        ("on_mention", c.on_mention),
        ("mention_chip", c.mention_chip),
        ("mention_ink", c.mention_ink),
        ("mentioned", c.mentioned),
        ("target", c.target),
        ("code", c.code),
        ("link", c.link),
        ("spoiler", c.spoiler),
        ("spoiler_open", c.spoiler_open),
        ("online", c.online),
        ("online_text", c.online_text),
        ("pending", c.pending),
        ("pending_soft", c.pending_soft),
        ("pending_ink", c.pending_ink),
        ("danger", c.danger),
        ("on_danger", c.on_danger),
        ("danger_text", c.danger_text),
        ("self_muted", c.self_muted),
        ("selection", c.selection),
        ("video", c.video),
        ("on_video", c.on_video),
        ("transparent", c.transparent),
    ]
}

/// F493: the 47 colors, translucent ones included.
#[test]
fn every_color_drawn_is_the_one_of_before() {
    for (theme, frozen) in BOTH {
        let colors = named(&built_in(theme).color);
        let names = colors.map(|(name, _)| name);
        let before: Vec<_> = frozen.colors.iter().map(|(name, ..)| *name).collect();
        assert_eq!(names.as_slice(), before, "{theme:?}");
        for ((name, color), (_, rgb, alpha)) in colors.iter().zip(frozen.colors) {
            let before = converted(*rgb, *alpha);
            assert_eq!(bits(*color), bits(before), "{theme:?} {name}");
        }
    }
}

#[test]
fn every_tint_drawn_is_the_one_of_before() {
    for (theme, frozen) in BOTH {
        let tints = built_in(theme).color.tints;
        for (tint, (fill, ink)) in tints.iter().zip(frozen.tints) {
            assert_eq!(bits(tint.fill), bits(converted(fill, 1.0)), "{theme:?}");
            assert_eq!(bits(tint.ink), bits(converted(ink, 1.0)), "{theme:?}");
        }
    }
}

fn same_shadow(shadow: &BoxShadow, before: &FrozenShadow) {
    assert_eq!(
        bits(shadow.color),
        bits(converted(before.color, before.alpha))
    );
    let length = |length: Pixels| f32::from(length).to_bits();
    assert_eq!(length(shadow.offset.x), 0f32.to_bits());
    assert_eq!(length(shadow.offset.y), before.y.to_bits());
    assert_eq!(length(shadow.blur_radius), before.blur.to_bits());
    assert_eq!(length(shadow.spread_radius), before.spread.to_bits());
}

#[test]
fn every_shadow_drawn_is_the_one_of_before() {
    for (theme, frozen) in BOTH {
        let Shadows {
            panel,
            card,
            floating,
            speaking,
        } = built_in(theme).shadow;
        let ([card], [floating]) = (card.as_slice(), floating.as_slice()) else {
            panic!("{theme:?}: {card:?} {floating:?}");
        };
        same_shadow(card, &frozen.card);
        same_shadow(floating, &frozen.floating);
        // Neither the panels nor who speaks had any.
        assert_eq!((panel, speaking), (Vec::new(), Vec::new()), "{theme:?}");
    }
}

/// F493: the backdrop is drawn from the values the byte tests of
/// `client-core` read (`f493_backdrop.rs`).
#[test]
fn the_backdrop_is_drawn_from_the_values_of_the_theme() {
    for theme in BuiltIn::ALL {
        let values = theme.theme().unwrap();
        let paint = Theme::new(&values).backdrop;
        assert_eq!(paint.blobs, values.backdrop.blobs, "{theme:?}");
        assert_eq!(paint.grain, values.backdrop.grain, "{theme:?}");
        let background = converted(paint.background.hex(), 1.0);
        let color = Theme::new(&values).color.background;
        assert_eq!(bits(color), bits(background), "{theme:?}");
    }
}

/// F161, F162: a theme replaces the applied one only if its values differ.
#[test]
fn a_theme_applies_once() {
    let values = |theme: BuiltIn| Arc::new(theme.theme().unwrap());
    let active = ActiveTheme::new(values(BuiltIn::Dark));
    assert_eq!(*active.theme, built_in(BuiltIn::Dark));
    assert!(active.replaced_by(&active.values).is_none());
    assert!(active.replaced_by(&values(BuiltIn::Dark)).is_none());
    let next = active.replaced_by(&values(BuiltIn::Light)).unwrap();
    assert_eq!(*next.theme, built_in(BuiltIn::Light));
}
