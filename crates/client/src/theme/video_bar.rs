//! Dimensions of the bar under the video (F528), in its two forms. Every line
//! has its height, so that the bar keeps its own whatever it says: were it to
//! change, the player would gain and lose its room in turn (F532). The same in
//! light and dark.

use gpui::{Pixels, px};

/// How the bar is laid, by its width alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarForm {
    /// Texts and buttons side by side, over the progress.
    Wide,
    /// Three lines: the texts, the buttons, the progress.
    Narrow,
}

/// One form.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BarSizes {
    /// Inner margins, at the sides then at the top and bottom.
    pub(crate) pad: (Pixels, Pixels),
    /// Between two lines.
    pub(crate) lines: Pixels,
    /// Between two buttons.
    pub(crate) gap: Pixels,
    /// Height of the texts.
    pub(crate) texts: Pixels,
    /// Side of a button, and height of the speeds.
    pub(crate) button: Pixels,
    /// Height of "Watch" and of what takes its place.
    pub(crate) main: Pixels,
    /// Margin at each side of a speed.
    pub(crate) speed: Pixels,
    /// Height of the progress.
    pub(crate) progress: Pixels,
}

/// The bar of the video.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VideoBarSizes {
    /// Width from which it is [`BarForm::Wide`].
    pub(crate) wide_from: Pixels,
    pub(crate) wide: BarSizes,
    pub(crate) narrow: BarSizes,
    /// Width of the time elapsed under an hour, then over: the progress beside
    /// it does not move under the pointer.
    pub(crate) time: (Pixels, Pixels),
}

impl VideoBarSizes {
    pub(crate) fn new() -> Self {
        Self {
            wide_from: px(840.),
            wide: BarSizes {
                pad: (px(14.), px(11.)),
                lines: px(11.),
                gap: px(6.),
                texts: px(41.),
                button: px(32.),
                main: px(32.),
                speed: px(8.),
                progress: px(20.),
            },
            narrow: BarSizes {
                pad: (px(8.), px(6.)),
                lines: px(4.),
                gap: px(4.),
                texts: px(24.),
                button: px(26.),
                main: px(24.),
                speed: px(3.),
                progress: px(18.),
            },
            time: (px(36.), px(54.)),
        }
    }

    /// The form a bar of this width has.
    pub(crate) fn form(&self, width: Pixels) -> BarForm {
        if width >= self.wide_from {
            BarForm::Wide
        } else {
            BarForm::Narrow
        }
    }

    pub(crate) fn of(&self, form: BarForm) -> &BarSizes {
        match form {
            BarForm::Wide => &self.wide,
            BarForm::Narrow => &self.narrow,
        }
    }

    /// Height of the bar, its `border` included.
    pub(crate) fn height(&self, form: BarForm, border: Pixels) -> Pixels {
        let sizes = self.of(form);
        let lines = match form {
            BarForm::Wide => sizes.texts + sizes.lines + sizes.progress,
            BarForm::Narrow => sizes.texts + sizes.button + sizes.progress + sizes.lines * 2.,
        };
        lines + (sizes.pad.1 + border) * 2.
    }
}
