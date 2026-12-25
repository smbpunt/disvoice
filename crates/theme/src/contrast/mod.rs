//! Contrast of the texts with what they cover (F492, F501), by the formula of
//! WCAG 2.
//!
//! A text is judged at the worst place of the backdrop: bare, on each stop of
//! the blobs, on the edges darkened by the vignette, on the lightest and the
//! darkest color of the image under its veil. The backdrop goes from one to
//! the other without a break: a text darker than one of these places and
//! lighter than another vanishes somewhere between them, and its contrast
//! is 1. The strokes of a point (grid, lines, horizon) and the grain do not
//! count.

mod pairs;
mod scene;
mod shadows;

use crate::color::Rgb;
use crate::key::ColorKey;
use crate::theme::Theme;
use pairs::{Pair, Role};

/// Least contrast of a text.
const TEXT_MINIMUM: f64 = 4.5;

/// Lightest and darkest colors of the background image, once reduced, given
/// by who decodes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageTones {
    /// The lightest.
    pub lightest: Rgb,
    /// The darkest.
    pub darkest: Rgb,
}

/// A text that is hard to read: does not prevent the theme from being used.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastWarning {
    /// Path of its color: `colors.faint`, `avatars.coral.ink`.
    pub text: String,
    /// Path of the color it is read on, at worst.
    pub on: String,
    /// Contrast there, from 1 to less than 4.5.
    pub ratio: f64,
}

impl Theme {
    /// Is it a dark theme: its text is lighter than its background? For what
    /// the system draws around it, like the title bar of a window.
    pub fn is_dark(&self) -> bool {
        let light = |key| scene::luminance(scene::shade(self.colors.get(key).rgb));
        light(ColorKey::Text) > light(ColorKey::Background)
    }

    /// Texts under 4.5:1, one warning for each color, at its worst place
    /// (F501). `image` is that of the background; without it, the theme is
    /// judged as shown without its image.
    pub fn contrast_warnings(&self, image: Option<ImageTones>) -> Vec<ContrastWarning> {
        let scenes = scene::scenes(self, image);
        let mut warnings: Vec<ContrastWarning> = Vec::new();
        for pair in pairs::pairs(self) {
            let ratio = scene::worst(&pair, &scenes);
            if pair.role != Role::Text || ratio >= TEXT_MINIMUM {
                continue;
            }
            let Pair { ink_key, on, .. } = pair;
            match warnings.iter_mut().find(|known| known.text == ink_key) {
                Some(known) if known.ratio <= ratio => {}
                Some(known) => (known.on, known.ratio) = (on, ratio),
                None => warnings.push(ContrastWarning {
                    text: ink_key,
                    on,
                    ratio,
                }),
            }
        }
        warnings
    }
}

#[cfg(test)]
mod tests;
