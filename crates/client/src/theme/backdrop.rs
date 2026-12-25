//! What a theme says of the backdrop of the window (F157, F493, F502).

use disvoice_theme::{Blob, Color, ColorKey, Grain, Rgb};
use gpui::Hsla;

use super::colors::hsla;

/// Values a backdrop is drawn from: two equal ones give the same images.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BackdropPaint {
    /// Solid background, on which the grain is computed.
    pub(crate) background: Rgb,
    pub(crate) grain: Grain,
    pub(crate) blobs: Vec<Blob>,
    /// `None` for what is at 0 %, here and below.
    pub(crate) grid: Option<StrokePaint>,
    /// Horizontal lines.
    pub(crate) lines: Option<StrokePaint>,
    pub(crate) horizon: Option<HorizonPaint>,
    /// Color of the corners; the image is computed from it.
    pub(crate) vignette: Color,
    /// Veil over the background image, without which it is not drawn.
    pub(crate) veil: Option<Hsla>,
}

/// Repeated strokes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StrokePaint {
    pub(crate) color: Hsla,
    /// Distance between two strokes, in points.
    pub(crate) step: f32,
}

/// Horizontal stroke, faded at both ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HorizonPaint {
    /// In the middle.
    pub(crate) color: Hsla,
    /// At both ends.
    pub(crate) faded: Hsla,
    /// Distance to the bottom edge, in points.
    pub(crate) bottom: f32,
}

impl BackdropPaint {
    pub(crate) fn new(theme: &disvoice_theme::Theme) -> Self {
        let backdrop = &theme.backdrop;
        let stroke = |pattern: disvoice_theme::Pattern| {
            Some(StrokePaint {
                color: drawn(pattern.color)?,
                step: pattern.step.get() as f32,
            })
        };
        Self {
            background: theme.colors.get(ColorKey::Background).rgb,
            grain: backdrop.grain,
            blobs: backdrop.blobs.clone(),
            grid: stroke(backdrop.grid),
            lines: stroke(backdrop.lines),
            horizon: drawn(backdrop.horizon.color).map(|color| HorizonPaint {
                color,
                faded: color.opacity(0.0),
                bottom: backdrop.horizon.bottom.get() as f32,
            }),
            vignette: backdrop.vignette,
            veil: backdrop.image.as_ref().map(|image| hsla(image.veil)),
        }
    }
}

/// Color to draw with; `None` at 0 %.
fn drawn(color: Color) -> Option<Hsla> {
    (color.opacity.get() > 0).then(|| hsla(color))
}

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;

    fn paint(theme: BuiltIn) -> BackdropPaint {
        BackdropPaint::new(&theme.theme().unwrap())
    }

    /// F493: "Light" and "Dark" draw their blobs and their grain, nothing
    /// more than before.
    #[test]
    fn light_and_dark_have_no_motif() {
        for theme in [BuiltIn::Light, BuiltIn::Dark] {
            let paint = paint(theme);
            assert_eq!((paint.grid, paint.lines), (None, None), "{theme:?}");
            assert_eq!((paint.horizon, paint.veil), (None, None), "{theme:?}");
            assert_eq!(paint.vignette.opacity.get(), 0, "{theme:?}");
            assert_eq!(paint.blobs.len(), 2, "{theme:?}");
            assert_ne!(paint.grain, Grain::None, "{theme:?}");
        }
    }

    /// F490, F496: each new theme has its motif, and only it.
    #[test]
    fn each_new_theme_has_its_motif() {
        let neon = paint(BuiltIn::Neon);
        assert_eq!(neon.lines.map(|lines| lines.step), Some(4.0));
        assert!(neon.grid.is_none() && neon.horizon.is_none());
        let red = paint(BuiltIn::BlackAndRed);
        assert!(red.lines.is_none() && red.grid.is_none() && red.horizon.is_none());
        assert_eq!(red.vignette.opacity.get(), 45);
        let lines = paint(BuiltIn::LightLines);
        assert_eq!(lines.grid.map(|grid| grid.step), Some(48.0));
        let horizon = lines.horizon.unwrap();
        assert_eq!(horizon.bottom, 140.0);
        assert_eq!((horizon.color.a, horizon.faded.a), (0.4, 0.0));
        for theme in [neon, red, lines] {
            assert_eq!((theme.blobs.len(), theme.grain), (1, Grain::None));
        }
    }

    /// F502: an image comes with its veil.
    #[test]
    fn an_image_has_its_veil() {
        let source = BuiltIn::Neon.source();
        let file = source.replacen("name = \"Neon\"", "name = \"Test\"", 1)
            + "\n[backdrop.image]\nfile = \"fond.png\"\nveil = \"#0E0F13 60%\"\n";
        let theme = disvoice_theme::Theme::parse(file.as_bytes()).unwrap();
        let veil = BackdropPaint::new(&theme).veil.unwrap();
        assert_eq!(veil.a, 0.6);
    }
}
