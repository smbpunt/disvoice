//! Contrast of the text/background pairs of each theme (WCAG 2): at least
//! 4.5 for regular text, 3 for muted, large or decorative text.

use std::sync::Arc;

use gpui::{Hsla, Rgba};

use disvoice_client_core::app::NamedColor;
use disvoice_theme::BuiltIn;

use super::{ActiveTheme, Colors, Theme, built_in};
use crate::views::composer::suggestion_colors;
use crate::views::widgets::{LinkGround, link_colors};

/// "Light" and "Dark", the two themes these thresholds were set for.
fn both() -> [(BuiltIn, Theme); 2] {
    [BuiltIn::Light, BuiltIn::Dark].map(|theme| (theme, built_in(theme)))
}

/// Opaque color of a translucent color laid on `below`.
fn over(color: Hsla, below: Rgba) -> Rgba {
    let top = Rgba::from(color);
    let mix = |a: f32, b: f32| a * top.a + b * (1.0 - top.a);
    Rgba {
        r: mix(top.r, below.r),
        g: mix(top.g, below.g),
        b: mix(top.b, below.b),
        a: 1.0,
    }
}

fn luminance(color: Rgba) -> f32 {
    let linear = |c: f32| {
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// WCAG contrast ratio between two opaque colors.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Verified pair: name, text, background (already opaque), threshold.
struct Pair {
    name: String,
    ratio: f32,
    minimum: f32,
}

/// Thresholds.
const BODY: f32 = 4.5;
const SOFT: f32 = 3.0;

/// Mockup pairs kept as they are under their threshold (listed in the
/// T47 report): white text on the coral accent `#E2552F` (3.77),
/// that of the buttons and of the chosen nickname after `@` of the mockup.
const KEPT_FROM_MOCKUP: [&str; 1] = ["on_accent / accent"];

/// Pair to verify: name, text, opaque background, threshold.
type Check = (String, Hsla, Rgba, f32);

fn pairs(theme: &Theme) -> Vec<Pair> {
    let c = &theme.color;
    let background = Rgba::from(c.background);
    let panel = over(c.panel, background);
    let mut checks = surface_checks(c, background, panel);
    checks.extend(colored_checks(c, background, panel));
    let mut out: Vec<Pair> = checks
        .into_iter()
        .map(|(name, text, below, minimum)| Pair {
            name,
            ratio: contrast(over(text, below), below),
            minimum,
        })
        .collect();
    out.extend(c.tints.iter().enumerate().map(|(index, tint)| Pair {
        name: format!("tint {index}"),
        ratio: contrast(Rgba::from(tint.ink), over(tint.fill, background)),
        minimum: BODY,
    }));
    out
}

/// Texts laid on the background, panels, cards and fields.
fn surface_checks(c: &Colors, background: Rgba, panel: Rgba) -> Vec<Check> {
    let card = over(c.card, background);
    let raised = over(c.raised, background);
    let field = over(c.field, panel);
    let mut checks = Vec::new();
    for (surface, below) in [("background", background), ("panel", panel)] {
        for (name, text, minimum) in [
            ("text", c.text, BODY),
            ("body", c.body, BODY),
            ("secondary", c.secondary, BODY),
            ("muted", c.muted, SOFT),
            ("online_text", c.online_text, BODY),
            ("danger_text", c.danger_text, BODY),
            ("alert_text", c.alert_text, BODY),
            ("accent_text", c.accent_text, SOFT),
            ("self_muted", c.self_muted, SOFT),
        ] {
            checks.push((format!("{name} / {surface}"), text, below, minimum));
        }
    }
    let named = [
        ("text / card", c.text, card, BODY),
        ("muted / card", c.muted, card, SOFT),
        ("text / raised", c.text, raised, BODY),
        ("muted / raised", c.muted, raised, SOFT),
        ("danger_text / raised", c.danger_text, raised, BODY),
        ("self_muted / raised", c.self_muted, raised, SOFT),
        ("secondary / raised", c.secondary, raised, BODY),
        ("online_text / raised", c.online_text, raised, BODY),
        ("pending_ink / raised", c.pending_ink, raised, BODY),
        ("text / field", c.text, field, BODY),
        ("placeholder / field", c.placeholder, field, SOFT),
        ("faint / panel", c.faint, panel, SOFT),
        ("text / selected", c.text, over(c.selected, panel), BODY),
        ("text / mentioned", c.text, over(c.mentioned, panel), BODY),
        ("text / target", c.text, over(c.target, panel), BODY),
        ("link / target", c.link, over(c.target, panel), SOFT),
        ("body / code", c.body, over(c.code, panel), BODY),
        (
            "body / spoiler_open",
            c.body,
            over(c.spoiler_open, panel),
            BODY,
        ),
        ("link / panel", c.link, panel, SOFT),
        ("link / mentioned", c.link, over(c.mentioned, panel), SOFT),
    ];
    checks
        .extend(named.map(|(name, text, below, minimum)| (name.to_owned(), text, below, minimum)));
    checks
}

/// Texts on a colored background: buttons, badges, mentions, banners.
fn colored_checks(c: &Colors, background: Rgba, panel: Rgba) -> Vec<Check> {
    let opaque = |color: Hsla| over(color, background);
    [
        ("on_solid / solid", c.on_solid, opaque(c.solid)),
        ("on_accent / accent", c.on_accent, opaque(c.accent)),
        (
            "accent_ink / accent_soft",
            c.accent_ink,
            opaque(c.accent_soft),
        ),
        ("on_mention / mention", c.on_mention, opaque(c.mention)),
        (
            "mention_ink / mention_chip",
            c.mention_ink,
            opaque(c.mention_chip),
        ),
        ("on_danger / danger", c.on_danger, opaque(c.danger)),
        ("on_alert / alert", c.on_alert, opaque(c.alert)),
        ("on_leave / leave", c.on_leave, opaque(c.leave)),
        (
            "pending_ink / pending_soft",
            c.pending_ink,
            opaque(c.pending_soft),
        ),
        ("on_solid / selected tab", c.on_solid, over(c.solid, panel)),
        ("on_video / video", c.on_video, opaque(c.video)),
    ]
    .map(|(name, text, below)| (name.to_owned(), text, below, BODY))
    .into()
}

#[test]
fn every_text_pair_is_readable() {
    let mut failures = Vec::new();
    for (name, theme) in both() {
        for pair in pairs(&theme) {
            let kept = KEPT_FROM_MOCKUP.contains(&pair.name.as_str());
            let line = format!("{name:?} {} : {:.2}", pair.name, pair.ratio);
            if pair.ratio >= pair.minimum {
                continue;
            }
            if !kept {
                failures.push(line);
            } else {
                // Even when kept, a mockup pair stays readable as
                // large or muted text; its value is printed
                // (`--nocapture`) for the report.
                println!("kept from the mockup: {line}");
                assert!(pair.ratio >= 2.0, "{line}");
            }
        }
    }
    assert!(
        failures.is_empty(),
        "insufficient contrast:\n{}",
        failures.join("\n")
    );
}

#[test]
fn contrast_matches_known_values() {
    let black = Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    let white = Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    assert!((contrast(black, white) - 21.0).abs() < 0.01);
    assert!((contrast(white, white) - 1.0).abs() < 1e-6);
}

#[test]
fn light_and_dark_differ_but_share_their_metrics() {
    let [(_, light), (_, dark)] = both();
    assert_ne!(light.color, dark.color);
    assert_eq!(light.text, dark.text);
    assert_eq!(light.space, dark.space);
    assert_eq!(light.radius, dark.radius);
    assert_eq!(light.color.accent, dark.color.accent);
}

/// Hover states actually drawn: link on a panel and on the
/// error banner, proposed nickname (selected or not) in its list.
fn hover_pairs(theme: &Theme) -> Vec<Pair> {
    let c = &theme.color;
    let background = Rgba::from(c.background);
    let panel = over(c.panel, background);
    let raised = over(c.raised, background);
    let alert = over(c.alert, background);
    let mut out = Vec::new();
    for (name, ground, below, minimum) in [
        ("link / panel", LinkGround::Panel, panel, SOFT),
        ("link / error banner", LinkGround::Alert, alert, BODY),
    ] {
        let (rest, hover) = link_colors(ground, theme);
        for (state, ink) in [("rest", rest), ("hover", hover)] {
            out.push(Pair {
                name: format!("{name} ({state})"),
                ratio: contrast(over(ink, below), below),
                minimum,
            });
        }
    }
    for selected in [false, true] {
        let (rest, text, hover) = suggestion_colors(selected, theme);
        let below = over(hover.unwrap_or(rest), raised);
        out.push(Pair {
            name: format!("hovered proposed nickname (selected: {selected})"),
            ratio: contrast(over(text, below), below),
            // The chosen nickname is the mockup accent, kept at 3.77.
            minimum: SOFT,
        });
    }
    out
}

#[test]
fn hovered_states_stay_readable() {
    let failures: Vec<String> = both()
        .iter()
        .flat_map(|(name, theme)| {
            hover_pairs(theme)
                .into_iter()
                .filter(|pair| pair.ratio < pair.minimum)
                .map(|pair| format!("{name:?} {} : {:.2}", pair.name, pair.ratio))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        failures.is_empty(),
        "unreadable hover:\n{}",
        failures.join("\n")
    );
}

/// Opaque color `0xRRGGBB`.
fn hex(color: u32) -> Rgba {
    let [_, r, g, b] = color.to_be_bytes().map(|byte| f32::from(byte) / 255.0);
    Rgba { r, g, b, a: 1.0 }
}

fn same(a: Hsla, b: Rgba) -> bool {
    let a = Rgba::from(a);
    [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
        .iter()
        .all(|(x, y)| (x - y).abs() < 0.002)
}

/// F160: the coral accent is the same in both themes.
#[test]
fn the_accent_is_coral_in_both_themes() {
    for (name, theme) in both() {
        assert!(same(theme.color.accent, hex(0xE2552F)), "{name:?}");
    }
}

/// F157, F161: plain background of each theme.
#[test]
fn each_theme_has_its_background() {
    assert!(same(
        built_in(BuiltIn::Light).color.background,
        hex(0xF6F5F2)
    ));
    assert!(same(
        built_in(BuiltIn::Dark).color.background,
        hex(0x101115)
    ));
}

/// F158: the panels let the background show through.
#[test]
fn panels_are_translucent_in_both_themes() {
    for (name, theme) in both() {
        assert!(theme.color.panel.a < 1.0, "{name:?}");
        assert!(theme.color.panel.a > 0.0, "{name:?}");
    }
}

/// F617: the colors of the roles follow the background image once it is drawn,
/// and only a change of its tones draws the windows again.
#[test]
fn the_role_colors_follow_the_background_image() {
    let file = BuiltIn::Neon
        .source()
        .replacen("name = \"Neon\"", "name = \"Test\"", 1)
        .replacen("panel = \"#17181E 86%\"", "panel = \"#17181E 70%\"", 1)
        + "\n[backdrop.image]\nfile = \"fond.png\"\nveil = \"#0E0F13 40%\"\n";
    let values = disvoice_theme::Theme::parse(file.as_bytes()).unwrap();
    let bare = ActiveTheme::new(Arc::new(values));
    let white = disvoice_theme::Rgb::new(255, 255, 255);
    let tones = Some(disvoice_theme::ImageTones {
        lightest: white,
        darkest: white,
    });
    assert!(bare.with_image(None).is_none());
    let drawn = bare.with_image(tones).unwrap();
    let gray = |active: &ActiveTheme| active.theme.color.named(NamedColor::Gray);
    assert!(gray(&drawn).l > gray(&bare).l, "a lighter ground");
    assert!(drawn.with_image(tones).is_none());
    assert!(drawn.replaced_by(&drawn.values).is_none());
    assert_eq!(*drawn.with_image(None).unwrap().theme, *bare.theme);
}
