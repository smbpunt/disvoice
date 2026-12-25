//! Shadows, converted from the values of a theme (F493).

use gpui::{BoxShadow, point, px};

use super::colors::hsla;

/// Shadows of the elements laid over others, as `.shadow(…)` takes them: none
/// for one the theme sets at 0 %.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shadows {
    /// Panel.
    pub(crate) panel: Vec<BoxShadow>,
    /// Card, tooltip.
    pub(crate) card: Vec<BoxShadow>,
    /// Menu, modal window.
    pub(crate) floating: Vec<BoxShadow>,
    /// Halo around who speaks, in the call view (F490).
    pub(crate) speaking: Vec<BoxShadow>,
}

impl Shadows {
    pub(super) fn new(shadows: &disvoice_theme::Shadows) -> Self {
        Self {
            panel: drawn(shadows.panel),
            card: drawn(shadows.card),
            floating: drawn(shadows.floating),
            speaking: drawn(shadows.speaking),
        }
    }
}

fn drawn(shadow: disvoice_theme::Shadow) -> Vec<BoxShadow> {
    if shadow.color.opacity.get() == 0 {
        return Vec::new();
    }
    let points = |number: i32| px(number as f32);
    vec![BoxShadow {
        color: hsla(shadow.color),
        offset: point(points(0), points(shadow.y.get())),
        blur_radius: points(shadow.blur.get()),
        spread_radius: points(shadow.spread.get()),
    }]
}
