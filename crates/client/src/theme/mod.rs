//! Interface theme (F156): all the colors, text sizes,
//! weights, radii, spacings, dimensions, shadows and fonts. Colors, shadows,
//! fonts of the titles and backdrop come from the values of a theme file (`disvoice-theme`,
//! F493); the rest is written here, the same for all.
//!
//! The applied theme is a GPUI global value ([`ActiveTheme`]), the
//! same for all windows of the client. Which one applies is
//! decided by the model (`AppView::theme`, F161, F162); [`apply`] only
//! converts its values and redraws the windows.

mod backdrop;
mod colors;
mod emoji;
mod gif_grid;
#[cfg(test)]
mod identity;
#[cfg(test)]
mod keys;
mod launcher;
mod metrics;
mod pictures;
mod search;
mod shadows;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod title_bar;
mod typefaces;
mod video_bar;
mod viewer;

use std::rc::Rc;
use std::sync::Arc;

use disvoice_theme::ImageTones;
use gpui::{App, Global};

pub(crate) use backdrop::{BackdropPaint, HorizonPaint, StrokePaint};
pub(crate) use colors::{Colors, TintColors};
pub(crate) use emoji::EmojiSizes;
pub(crate) use gif_grid::GifGridSizes;
pub(crate) use launcher::LauncherSizes;
pub(crate) use metrics::{Opacities, Radii, Sizes, Spacing, TextSizes, Weights};
pub(crate) use pictures::PictureSizes;
pub(crate) use search::SearchSizes;
pub(crate) use shadows::Shadows;
#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
pub(crate) use title_bar::CaptionButtons;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) use title_bar::TitleBarSizes;
#[cfg(target_os = "windows")]
pub(crate) use title_bar::{CaptionButton, caption_hover};
#[cfg(test)]
pub(crate) use typefaces::Face;
pub(crate) use typefaces::Fonts;
pub(crate) use video_bar::{BarForm, BarSizes, VideoBarSizes};
pub(crate) use viewer::ViewerSizes;

/// A complete theme.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Theme {
    /// Lighter text than background: for what the system draws.
    pub(crate) dark: bool,
    pub(crate) color: Colors,
    pub(crate) text: TextSizes,
    pub(crate) weight: Weights,
    pub(crate) radius: Radii,
    pub(crate) space: Spacing,
    pub(crate) size: Sizes,
    pub(crate) shadow: Shadows,
    pub(crate) backdrop: BackdropPaint,
    pub(crate) opacity: Opacities,
    pub(crate) font: Fonts,
    /// Emoji picker and reactions.
    pub(crate) emoji: EmojiSizes,
    /// Grid of the GIF library (F588).
    pub(crate) gif_grid: GifGridSizes,
    /// Search bar.
    pub(crate) search: SearchSizes,
    /// Controls of the watched share in the call view.
    pub(crate) viewer: ViewerSizes,
    /// Bar under the video (F528).
    pub(crate) video_bar: VideoBarSizes,
    /// Launcher of the shares (F448).
    pub(crate) launcher: LauncherSizes,
    /// Files of a message and image viewer (F240 to F243).
    pub(crate) pictures: PictureSizes,
    /// Top row, title bar of the window (F228), where the client draws it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) title_bar: TitleBarSizes,
}

impl Theme {
    /// Theme drawn from these values. Only the colors, the shadows, the
    /// backdrop and the fonts of the titles depend on them; sizes and shapes
    /// are common to all (F156). Without its background image: see
    /// [`Self::over_image`].
    pub(crate) fn new(values: &disvoice_theme::Theme) -> Self {
        Self::over_image(values, None)
    }

    /// Same, its background image drawn: the colors of the roles stay readable
    /// over these tones (F617).
    fn over_image(values: &disvoice_theme::Theme, image: Option<ImageTones>) -> Self {
        Self {
            dark: values.is_dark(),
            color: Colors::new(values, image),
            shadow: Shadows::new(&values.shadows),
            backdrop: BackdropPaint::new(values),
            font: Fonts::new(&values.fonts),
            text: TextSizes::new(),
            weight: Weights::new(),
            radius: Radii::new(),
            space: Spacing::new(),
            size: Sizes::new(),
            opacity: Opacities::new(),
            emoji: EmojiSizes::new(),
            gif_grid: GifGridSizes::new(),
            search: SearchSizes::new(),
            viewer: ViewerSizes::new(),
            video_bar: VideoBarSizes::new(),
            launcher: LauncherSizes::new(),
            pictures: PictureSizes::new(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            title_bar: TitleBarSizes::new(),
        }
    }
}

/// The theme that applies, the only one there is at a time, with the values
/// it was drawn from.
pub(crate) struct ActiveTheme {
    values: Arc<disvoice_theme::Theme>,
    /// Those of its background image, while it is drawn.
    image: Option<ImageTones>,
    theme: Rc<Theme>,
}

impl Global for ActiveTheme {}

impl ActiveTheme {
    fn new(values: Arc<disvoice_theme::Theme>) -> Self {
        Self {
            theme: Rc::new(Theme::new(&values)),
            values,
            image: None,
        }
    }

    /// The same theme once its background image is drawn, or no longer;
    /// nothing if that changes nothing.
    fn with_image(&self, image: Option<ImageTones>) -> Option<Self> {
        (self.image != image).then(|| Self {
            values: Arc::clone(&self.values),
            image,
            theme: Rc::new(Theme::over_image(&self.values, image)),
        })
    }

    /// What replaces this theme when the model asks for `values`: nothing if
    /// they already apply.
    fn replaced_by(&self, values: &Arc<disvoice_theme::Theme>) -> Option<Self> {
        let same = Arc::ptr_eq(&self.values, values) || self.values == *values;
        (!same).then(|| Self::new(Arc::clone(values)))
    }
}

/// Sets the global theme at launch, before any window: that of the model's
/// first view (the system one when the choice is "System", F162), without a
/// flash of another theme.
pub(crate) fn install(values: Arc<disvoice_theme::Theme>, cx: &mut App) {
    cx.set_global(ActiveTheme::new(values));
}

/// Applies the theme decided by the model; if it changes, all the
/// windows of the client are redrawn, and those observing the theme
/// (the backdrop, drawn cached) are notified by `set_global`.
pub(crate) fn apply(values: &Arc<disvoice_theme::Theme>, cx: &mut App) {
    if let Some(next) = cx.global::<ActiveTheme>().replaced_by(values) {
        cx.set_global(next);
        cx.refresh_windows();
    }
}

/// Tones of the background image that is drawn, told by the backdrop once it
/// has it; the windows are redrawn if they change.
pub(crate) fn show_image(image: Option<ImageTones>, cx: &mut App) {
    if let Some(next) = cx.global::<ActiveTheme>().with_image(image) {
        cx.set_global(next);
        cx.refresh_windows();
    }
}

/// Applied theme. There is always one while a view is drawn: [`install`] runs
/// before the first window opens.
pub(crate) fn current(cx: &App) -> Rc<Theme> {
    Rc::clone(&cx.global::<ActiveTheme>().theme)
}

/// Theme of Disvoice, for the tests.
#[cfg(test)]
pub(crate) fn built_in(theme: disvoice_theme::BuiltIn) -> Theme {
    Theme::new(&theme.theme().unwrap())
}
