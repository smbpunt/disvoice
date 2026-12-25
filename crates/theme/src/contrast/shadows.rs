//! Texts that the halo of who speaks and the shadows of a panel and of a card
//! color (F490). That of a menu is left out: it lies over a page one does not
//! read meanwhile.

use super::pairs::{Pair, Role, TEXTS, pair};
use crate::color::{Color, Percent};
use crate::key::ColorKey as Key;
use crate::theme::{Shadow, Theme};

/// Points between the ring of who speaks and the name under it.
const NAME_GAP: i32 = 12;

/// Name of who speaks and what can be said under it: their state, the icons of
/// their microphone, why their webcam is not seen.
const AROUND_SPEECH: &[Key] = &[
    Key::Text,
    Key::Muted,
    Key::AccentText,
    Key::AlertText,
    Key::SelfMuted,
];

/// Texts over the halo, over the shadow of a panel or of a card seen through
/// it, and beside it. A shadow that is not drawn gives none.
pub(super) fn pairs(theme: &Theme) -> Vec<Pair> {
    let halo = ("shadows.speaking", theme.shadows.speaking);
    let surfaces = [
        ("shadows.panel", theme.shadows.panel, Key::Panel),
        ("shadows.card", theme.shadows.card, Key::Card),
    ];
    let mut pairs = Vec::new();
    if halo.1.color.opacity.get() > 0 {
        let color = beside(halo.1, halo.1.y.get() - NAME_GAP);
        let lit = |ink: &Key| on_shadow(theme, *ink, halo.0, color);
        pairs.extend(AROUND_SPEECH.iter().map(lit));
    }
    for (name, shadow, surface) in surfaces {
        if shadow.color.opacity.get() == 0 {
            continue;
        }
        let color = beside(shadow, shadow.y.get().abs());
        for ink in TEXTS {
            pairs.push(on_shadow(theme, *ink, name, color));
            // Whole under the surface itself.
            let mut through = pair(theme, Role::Text, *ink, &[surface]);
            through.layers.insert(0, shadow.color);
            pairs.push(through);
        }
    }
    pairs
}

fn on_shadow(theme: &Theme, ink: Key, name: &str, color: Color) -> Pair {
    Pair {
        on: name.to_owned(),
        layers: vec![color],
        ..pair(theme, Role::Text, ink, &[])
    }
}

/// What a shadow leaves outside the element it is under, `inside` points
/// further in than its edge before it spreads. The client draws it as a
/// Gaussian whose deviation is its blur; a straight edge, the strongest case.
fn beside(shadow: Shadow, inside: i32) -> Color {
    let depth = f64::from(shadow.spread.get() + inside);
    let strength = match f64::from(shadow.blur.get()) {
        0.0 if depth > 0.0 => 1.0,
        0.0 => 0.0,
        blur => 0.5 + 0.5 * error_function(depth / (blur * std::f64::consts::SQRT_2)),
    };
    let opacity = (f64::from(shadow.color.opacity.get()) * strength).ceil();
    Color {
        opacity: Percent::new(opacity as i64).unwrap_or(Percent::FULL),
        ..shadow.color
    }
}

/// The approximation of the shaders of the client (Abramowitz and Stegun,
/// 7.1.27), at 0.0005.
fn error_function(x: f64) -> f64 {
    let a = x.abs();
    let sum = 1.0 + (0.278_393 + (0.230_389 + (0.000_972 + 0.078_108 * a) * a) * a) * a;
    x.signum() * (1.0 - 1.0 / sum.powi(4))
}
