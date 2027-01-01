//! The nine colors a role can have (F592), as each theme shows them (F617):
//! the same hues everywhere, at the lightness that is read wherever a
//! nickname stands.

use super::scene::{self, Shade};
use super::{ImageTones, TEXT_MINIMUM};
use crate::color::Rgb;
use crate::key::ColorKey as Key;
use crate::oklch;
use crate::theme::Theme;

/// One value for each of the nine colors of a role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleColors<T> {
    /// White; the darkest of the nine on a light theme.
    pub white: T,
    /// Blue.
    pub blue: T,
    /// Green.
    pub green: T,
    /// Violet.
    pub violet: T,
    /// Pink.
    pub pink: T,
    /// Orange.
    pub orange: T,
    /// Turquoise.
    pub turquoise: T,
    /// Yellow.
    pub yellow: T,
    /// Gray.
    pub gray: T,
}

impl<T> RoleColors<T> {
    /// The nine values, each through `change`.
    pub fn map<U>(self, change: impl Fn(T) -> U) -> RoleColors<U> {
        RoleColors {
            white: change(self.white),
            blue: change(self.blue),
            green: change(self.green),
            violet: change(self.violet),
            pink: change(self.pink),
            orange: change(self.orange),
            turquoise: change(self.turquoise),
            yellow: change(self.yellow),
            gray: change(self.gray),
        }
    }
}

/// A color before a theme is known.
#[derive(Clone, Copy)]
struct Wished {
    hue: f64,
    chroma: f64,
    /// Lightness on a dark theme, then on a light one.
    lightness: [f64; 2],
}

const fn wished(hue: f64, chroma: f64, lightness: [f64; 2]) -> Wished {
    Wished {
        hue,
        chroma,
        lightness,
    }
}

const WISHED: RoleColors<Wished> = RoleColors {
    white: wished(0.0, 0.0, [0.97, 0.2]),
    blue: wished(258.0, 0.14, [0.74, 0.5]),
    green: wished(148.0, 0.16, [0.8, 0.5]),
    violet: wished(300.0, 0.15, [0.75, 0.48]),
    pink: wished(352.0, 0.16, [0.77, 0.54]),
    orange: wished(50.0, 0.14, [0.77, 0.54]),
    turquoise: wished(195.0, 0.12, [0.83, 0.52]),
    yellow: wished(98.0, 0.15, [0.88, 0.52]),
    gray: wished(0.0, 0.0, [0.7, 0.53]),
};

/// What a nickname has under it on its panel: nothing more, the pointer, a
/// message being edited, one that names me, one reached by a jump.
pub(super) const UNDER_NICKNAMES: [Option<Key>; 5] = [
    None,
    Some(Key::Hover),
    Some(Key::Selected),
    Some(Key::Mentioned),
    Some(Key::Target),
];

/// The ends of the lightness, and their colors.
const WHITE: (f64, Rgb) = (1.0, Rgb::new(255, 255, 255));
const BLACK: (f64, Rgb) = (0.0, Rgb::new(0, 0, 0));

/// Steps of lightness tried, from black to white.
const STEPS: u32 = 100;

/// Least and most light a nickname has under it in one place. The backdrop
/// goes from one to the other without a break.
#[derive(Debug, Clone, Copy)]
struct Ground {
    least: f64,
    most: f64,
}

impl Ground {
    /// Worst contrast of an opaque color of this luminance.
    fn contrast(self, ink: f64) -> f64 {
        if (self.least..=self.most).contains(&ink) {
            return 1.0;
        }
        scene::ratio(ink, self.least).min(scene::ratio(ink, self.most))
    }
}

/// Every place of a nickname: each layer, with and without the image.
fn grounds(theme: &Theme, image: Option<ImageTones>) -> Vec<Ground> {
    let panel = theme.colors.get(Key::Panel);
    let shadow = theme.shadows.panel.color;
    let scenes = scene::scenes(theme, image);
    let in_scene = |scene: &Vec<Shade>| {
        // The shadow of a translucent panel shows through it.
        let shaded = scene.iter().map(|shade| scene::over(shadow, *shade));
        let bases = scene.iter().copied().chain(shaded);
        let panels: Vec<Shade> = bases.map(|shade| scene::over(panel, shade)).collect();
        UNDER_NICKNAMES.map(|layer| {
            let layer = layer.map(|key| theme.colors.get(key));
            let lights = panels.iter().map(|panel| {
                scene::luminance(layer.map_or(*panel, |layer| scene::over(layer, *panel)))
            });
            let none = Ground {
                least: f64::INFINITY,
                most: 0.0,
            };
            lights.fold(none, |ground, light| Ground {
                least: ground.least.min(light),
                most: ground.most.max(light),
            })
        })
    };
    scenes.iter().flat_map(in_scene).collect()
}

fn worst(grounds: &[Ground], ink: f64) -> f64 {
    let ratios = grounds.iter().map(|ground| ground.contrast(ink));
    ratios.fold(f64::INFINITY, f64::min)
}

impl Theme {
    /// The colors of the roles on this theme (F617): 4.5:1 wherever a nickname
    /// stands in the chat and in the list of the members. Where no color has
    /// it, they come down to black or white, whichever is read best. `image`
    /// is that of the background, while it is drawn.
    ///
    /// To be kept as long as the theme applies, not computed for each drawing.
    pub fn role_colors(&self, image: Option<ImageTones>) -> RoleColors<Rgb> {
        let grounds = grounds(self, image);
        let light_ink = worst(&grounds, 1.0) >= worst(&grounds, 0.0);
        WISHED.map(|wished| readable(wished, &grounds, light_ink))
    }
}

/// The color wished, moved away from its grounds as little as it takes.
fn readable(wished: Wished, grounds: &[Ground], light_ink: bool) -> Rgb {
    let [on_dark, on_light] = wished.lightness;
    let (start, end) = match light_ink {
        true => (on_dark, WHITE),
        false => (on_light, BLACK),
    };
    let at = |step: u32| {
        let lightness = start + (end.0 - start) * f64::from(step) / f64::from(STEPS);
        oklch::rgb(lightness, wished.chroma, wished.hue)
    };
    let reads = |color: &Rgb| {
        let light = scene::luminance(scene::shade(*color));
        worst(grounds, light) >= TEXT_MINIMUM
    };
    (0..STEPS).map(at).find(reads).unwrap_or(end.1)
}

#[cfg(test)]
mod tests;
