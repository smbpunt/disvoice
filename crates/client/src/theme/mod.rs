//! Interface theme (F156): all the colors, text sizes,
//! weights, radii, spacings, dimensions, shadows and fonts, in two
//! values taken from the mockup, [`Theme::light`] and [`Theme::dark`].
//!
//! The applied theme is a GPUI global value ([`ActiveTheme`]), the
//! same for all windows of the client. The appearance to apply is
//! decided by the model (`AppView::appearance`, F161, F162); [`apply`] only
//! picks the matching value and redraws the windows.

mod colors;
mod emoji;
mod launcher;
mod metrics;
mod pictures;
mod search;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod title_bar;
mod viewer;

use std::rc::Rc;

use disvoice_client_core::app::Appearance;
use gpui::{App, Global};

pub(crate) use colors::{Colors, TintColors};
pub(crate) use emoji::EmojiSizes;
pub(crate) use launcher::LauncherSizes;
pub(crate) use metrics::{Fonts, Opacities, Radii, Shadows, Sizes, Spacing, TextSizes, Weights};
pub(crate) use pictures::PictureSizes;
pub(crate) use search::SearchSizes;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) use title_bar::TitleBarSizes;
#[cfg(target_os = "windows")]
pub(crate) use title_bar::{CaptionButton, caption_hover};
pub(crate) use viewer::ViewerSizes;

/// A complete theme.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Theme {
    /// Appearance this theme is for.
    pub(crate) appearance: Appearance,
    pub(crate) color: Colors,
    pub(crate) text: TextSizes,
    pub(crate) weight: Weights,
    pub(crate) radius: Radii,
    pub(crate) space: Spacing,
    pub(crate) size: Sizes,
    pub(crate) shadow: Shadows,
    pub(crate) opacity: Opacities,
    pub(crate) font: Fonts,
    /// Emoji picker and reactions.
    pub(crate) emoji: EmojiSizes,
    /// Search bar.
    pub(crate) search: SearchSizes,
    /// Controls of the watched share in the call view.
    pub(crate) viewer: ViewerSizes,
    /// Launcher of the shares (F448).
    pub(crate) launcher: LauncherSizes,
    /// Files of a message and image viewer (F240 to F243).
    pub(crate) pictures: PictureSizes,
    /// Top row, title bar of the window (F228), where the client draws it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) title_bar: TitleBarSizes,
}

impl Theme {
    /// Light theme.
    pub(crate) fn light() -> Self {
        Self::with(Appearance::Light, Colors::light())
    }

    /// Dark theme.
    pub(crate) fn dark() -> Self {
        Self::with(Appearance::Dark, Colors::dark())
    }

    fn with(appearance: Appearance, color: Colors) -> Self {
        Self {
            appearance,
            shadow: Shadows::new(color.shadow),
            color,
            text: TextSizes::new(),
            weight: Weights::new(),
            radius: Radii::new(),
            space: Spacing::new(),
            size: Sizes::new(),
            opacity: Opacities::new(),
            font: Fonts::new(),
            emoji: EmojiSizes::new(),
            search: SearchSizes::new(),
            viewer: ViewerSizes::new(),
            launcher: LauncherSizes::new(),
            pictures: PictureSizes::new(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            title_bar: TitleBarSizes::new(),
        }
    }
}

/// The two themes, computed once, and the one that applies.
pub(crate) struct ActiveTheme {
    light: Rc<Theme>,
    dark: Rc<Theme>,
    appearance: Appearance,
}

impl Global for ActiveTheme {}

impl ActiveTheme {
    /// The two themes, with `appearance` applied.
    fn new(appearance: Appearance) -> Self {
        Self {
            light: Rc::new(Theme::light()),
            dark: Rc::new(Theme::dark()),
            appearance,
        }
    }

    /// The same themes, with `appearance` applied.
    fn with(&self, appearance: Appearance) -> Self {
        Self {
            light: Rc::clone(&self.light),
            dark: Rc::clone(&self.dark),
            appearance,
        }
    }

    /// Theme of the applied appearance.
    fn theme(&self) -> Rc<Theme> {
        match self.appearance {
            Appearance::Light => Rc::clone(&self.light),
            Appearance::Dark => Rc::clone(&self.dark),
        }
    }
}

/// Sets the global theme at launch, before any window, in
/// the appearance of the model's first view (the system one when the
/// choice is "System", F162): no flash of another theme.
pub(crate) fn install(appearance: Appearance, cx: &mut App) {
    cx.set_global(ActiveTheme::new(appearance));
}

/// Applies the appearance decided by the model; if it changes, all the
/// windows of the client are redrawn, and those observing the theme
/// (the backdrop, drawn cached) are notified by `set_global`.
pub(crate) fn apply(appearance: Appearance, cx: &mut App) {
    let Some(active) = cx.try_global::<ActiveTheme>() else {
        return;
    };
    if active.appearance == appearance {
        return;
    }
    let next = active.with(appearance);
    cx.set_global(next);
    cx.refresh_windows();
}

/// Applied theme; dark if not yet set.
pub(crate) fn current(cx: &App) -> Rc<Theme> {
    match cx.try_global::<ActiveTheme>() {
        Some(active) => active.theme(),
        None => Rc::new(Theme::dark()),
    }
}
