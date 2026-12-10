//! Thème de l'interface (F156) : toutes les couleurs, tailles de texte,
//! graisses, rayons, espacements, dimensions, ombres et polices, en deux
//! valeurs relevées sur la maquette, [`Theme::light`] et [`Theme::dark`].
//!
//! Le thème appliqué est une valeur globale de GPUI ([`ActiveTheme`]), la
//! même pour toutes les fenêtres du client. L'apparence à appliquer est
//! décidée par le modèle (`AppView::appearance`, F161, F162) ; [`apply`] ne
//! fait que choisir la valeur correspondante et redessiner les fenêtres.

mod colors;
mod emoji;
mod metrics;
mod search;
#[cfg(test)]
mod tests;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod title_bar;

use std::rc::Rc;

use disvoice_client_core::app::Appearance;
use gpui::{App, Global};

pub(crate) use colors::Colors;
pub(crate) use emoji::EmojiSizes;
pub(crate) use metrics::{Fonts, Opacities, Radii, Shadows, Sizes, Spacing, TextSizes, Weights};
pub(crate) use search::SearchSizes;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(crate) use title_bar::TitleBarSizes;

/// Un thème complet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Theme {
    /// Apparence dont c'est le thème.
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
    /// Sélecteur d'emojis et réactions.
    pub(crate) emoji: EmojiSizes,
    /// Barre de recherche.
    pub(crate) search: SearchSizes,
    /// Top row, title bar of the window (F228), where the client draws it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) title_bar: TitleBarSizes,
}

impl Theme {
    /// Thème clair.
    pub(crate) fn light() -> Self {
        Self::with(Appearance::Light, Colors::light())
    }

    /// Thème sombre.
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
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            title_bar: TitleBarSizes::new(),
        }
    }
}

/// Les deux thèmes, calculés une fois, et celui qui s'applique.
pub(crate) struct ActiveTheme {
    light: Rc<Theme>,
    dark: Rc<Theme>,
    appearance: Appearance,
}

impl Global for ActiveTheme {}

impl ActiveTheme {
    /// Les deux thèmes, `appearance` appliquée.
    fn new(appearance: Appearance) -> Self {
        Self {
            light: Rc::new(Theme::light()),
            dark: Rc::new(Theme::dark()),
            appearance,
        }
    }

    /// Les mêmes thèmes, `appearance` appliquée.
    fn with(&self, appearance: Appearance) -> Self {
        Self {
            light: Rc::clone(&self.light),
            dark: Rc::clone(&self.dark),
            appearance,
        }
    }

    /// Thème de l'apparence appliquée.
    fn theme(&self) -> Rc<Theme> {
        match self.appearance {
            Appearance::Light => Rc::clone(&self.light),
            Appearance::Dark => Rc::clone(&self.dark),
        }
    }
}

/// Pose le thème global au lancement, avant toute fenêtre, dans
/// l'apparence de la première vue du modèle (celle du système quand le
/// choix est « Système », F162) : pas d'éclair d'un autre thème.
pub(crate) fn install(appearance: Appearance, cx: &mut App) {
    cx.set_global(ActiveTheme::new(appearance));
}

/// Applique l'apparence décidée par le modèle ; si elle change, toutes les
/// fenêtres du client sont redessinées, et ceux qui observent le thème
/// (le fond, dessiné en cache) prévenus par `set_global`.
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

/// Thème appliqué ; sombre s'il n'est pas encore posé.
pub(crate) fn current(cx: &App) -> Rc<Theme> {
    match cx.try_global::<ActiveTheme>() {
        Some(active) => active.theme(),
        None => Rc::new(Theme::dark()),
    }
}
