//! Contraste des couples texte/fond de chaque thème (WCAG 2) : au moins
//! 4,5 pour le texte courant, 3 pour le texte atténué, large ou décoratif.

use gpui::{Hsla, Rgba};

use disvoice_client_core::app::Appearance;

use super::{ActiveTheme, Colors, Theme};
use crate::views::composer::suggestion_colors;
use crate::views::widgets::{LinkGround, link_colors};

/// Couleur opaque d'une couleur translucide posée sur `below`.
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

/// Rapport de contraste WCAG entre deux couleurs opaques.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Couple vérifié : nom, texte, fond (déjà opaque), seuil.
struct Pair {
    name: String,
    ratio: f32,
    minimum: f32,
}

/// Seuils.
const BODY: f32 = 4.5;
const SOFT: f32 = 3.0;

/// Couples de la maquette gardés tels quels sous leur seuil (listés dans le
/// rapport de T47) : texte blanc sur l'accent corail `#E2552F` (3,77),
/// celui des boutons et du pseudo choisi après `@` de la maquette.
const KEPT_FROM_MOCKUP: [&str; 1] = ["on_accent / accent"];

/// Couple à vérifier : nom, texte, fond opaque, seuil.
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

/// Textes posés sur le fond, les panneaux, les cartes et les champs.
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

/// Textes sur un fond de couleur : boutons, pastilles, mentions, bandeaux.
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
    for theme in [Theme::light(), Theme::dark()] {
        for pair in pairs(&theme) {
            let kept = KEPT_FROM_MOCKUP.contains(&pair.name.as_str());
            let line = format!("{:?} {} : {:.2}", theme.appearance, pair.name, pair.ratio);
            if pair.ratio >= pair.minimum {
                continue;
            }
            if !kept {
                failures.push(line);
            } else {
                // Même gardé, un couple de la maquette reste lisible en
                // texte large ou atténué ; sa valeur est affichée
                // (`--nocapture`) pour le rapport.
                println!("gardé de la maquette : {line}");
                assert!(pair.ratio >= 2.0, "{line}");
            }
        }
    }
    assert!(
        failures.is_empty(),
        "contraste insuffisant :\n{}",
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
    let (light, dark) = (Theme::light(), Theme::dark());
    assert_ne!(light.color, dark.color);
    assert_eq!(light.text, dark.text);
    assert_eq!(light.space, dark.space);
    assert_eq!(light.radius, dark.radius);
    assert_eq!(light.color.accent, dark.color.accent);
}

/// États de survol réellement dessinés : lien sur un panneau et sur le
/// bandeau d'erreur, pseudo proposé (choisi ou non) dans sa liste.
fn hover_pairs(theme: &Theme) -> Vec<Pair> {
    let c = &theme.color;
    let background = Rgba::from(c.background);
    let panel = over(c.panel, background);
    let raised = over(c.raised, background);
    let danger = over(c.danger, background);
    let mut out = Vec::new();
    for (name, ground, below, minimum) in [
        ("lien / panneau", LinkGround::Panel, panel, SOFT),
        ("lien / bandeau d'erreur", LinkGround::Danger, danger, BODY),
    ] {
        let (rest, hover) = link_colors(ground, theme);
        for (state, ink) in [("repos", rest), ("survol", hover)] {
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
            name: format!("pseudo proposé survolé (choisi : {selected})"),
            ratio: contrast(over(text, below), below),
            // Le pseudo choisi est l'accent de la maquette, gardé à 3,77.
            minimum: SOFT,
        });
    }
    out
}

#[test]
fn hovered_states_stay_readable() {
    let failures: Vec<String> = [Theme::light(), Theme::dark()]
        .iter()
        .flat_map(|theme| {
            hover_pairs(theme)
                .into_iter()
                .filter(|pair| pair.ratio < pair.minimum)
                .map(|pair| format!("{:?} {} : {:.2}", theme.appearance, pair.name, pair.ratio))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        failures.is_empty(),
        "survol illisible :\n{}",
        failures.join("\n")
    );
}

/// Couleur `0xRRGGBB` opaque.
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

/// F160 : l'accent corail est le même dans les deux thèmes.
#[test]
fn the_accent_is_coral_in_both_themes() {
    for theme in [Theme::light(), Theme::dark()] {
        assert!(
            same(theme.color.accent, hex(0xE2552F)),
            "{:?}",
            theme.appearance
        );
    }
}

/// F157, F161 : fond uni de chaque thème.
#[test]
fn each_theme_has_its_background() {
    assert!(same(Theme::light().color.background, hex(0xF6F5F2)));
    assert!(same(Theme::dark().color.background, hex(0x101115)));
}

/// F158 : les panneaux laissent voir le fond.
#[test]
fn panels_are_translucent_in_both_themes() {
    for theme in [Theme::light(), Theme::dark()] {
        assert!(theme.color.panel.a < 1.0, "{:?}", theme.appearance);
        assert!(theme.color.panel.a > 0.0, "{:?}", theme.appearance);
    }
}

/// F161, F162 : l'apparence donnée par le modèle choisit le thème.
#[test]
fn the_appearance_picks_the_theme() {
    let active = ActiveTheme::new(Appearance::Dark);
    assert_eq!(active.theme().appearance, Appearance::Dark);
    assert_eq!(
        active.with(Appearance::Light).theme().appearance,
        Appearance::Light
    );
    let light = ActiveTheme::new(Appearance::Light);
    assert_eq!(light.theme().appearance, Appearance::Light);
    assert_eq!(*light.theme(), Theme::light());
    assert_eq!(*light.with(Appearance::Dark).theme(), Theme::dark());
}
