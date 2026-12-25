//! What a theme says of the backdrop of the window (F157, F493).

use disvoice_theme::{Blob, ColorKey, Grain, Rgb};

/// Values the images of a backdrop are computed from: two equal ones give the
/// same images.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BackdropPaint {
    /// Solid background, on which the grain is computed.
    pub(crate) background: Rgb,
    pub(crate) grain: Grain,
    pub(crate) blobs: Vec<Blob>,
}

impl BackdropPaint {
    pub(crate) fn new(theme: &disvoice_theme::Theme) -> Self {
        Self {
            background: theme.colors.get(ColorKey::Background).rgb,
            grain: theme.backdrop.grain,
            blobs: theme.backdrop.blobs.clone(),
        }
    }
}
