//! Shadows, converted from the values of a theme (F493).

use gpui::{BoxShadow, point, px};

use super::colors::hsla;

/// Shadows of the elements laid over others.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shadows {
    /// Card, tooltip.
    pub(crate) card: BoxShadow,
    /// Menu, modal window.
    pub(crate) floating: BoxShadow,
}

impl Shadows {
    pub(super) fn new(shadows: &disvoice_theme::Shadows) -> Self {
        Self {
            card: box_shadow(shadows.card),
            floating: box_shadow(shadows.floating),
        }
    }
}

fn box_shadow(shadow: disvoice_theme::Shadow) -> BoxShadow {
    let points = |number: i32| px(number as f32);
    BoxShadow {
        color: hsla(shadow.color),
        offset: point(points(0), points(shadow.y.get())),
        blur_radius: points(shadow.blur.get()),
        spread_radius: points(shadow.spread.get()),
    }
}
