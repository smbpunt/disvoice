//! Onglet « Apparence » (F161, F162, F186) : thème et langue choisis,
//! gardés dans `interface.json`, et ce que le système en dit. La langue
//! affichée et le thème appliqué se déduisent du choix et du système à
//! chaque écran : un changement s'applique tout de suite, sans relancer.

use super::super::command::Command;
use super::super::interface_prefs::{Appearance, InterfacePrefs, ThemeChoice};
use super::AppModel;
use crate::i18n::{Lang, LanguageChoice};

impl AppModel {
    /// Réglages d'interface relus au lancement, langue du système telle
    /// que le système la rend (F186) et apparence du système (F162), avant
    /// tout message.
    pub(crate) fn set_interface(
        &mut self,
        prefs: InterfacePrefs,
        locale: &str,
        appearance: Appearance,
    ) {
        self.interface = prefs;
        self.system_language(locale);
        self.system_appearance = appearance;
    }

    /// Langue affichée : celle choisie, ou celle du système (F186).
    pub(crate) fn lang(&self) -> Lang {
        self.interface.language.resolve(self.system_lang)
    }

    /// Apparence appliquée : celle choisie, ou celle du système (F161,
    /// F162).
    pub(crate) fn appearance(&self) -> Appearance {
        self.interface.theme.resolve(self.system_appearance)
    }

    pub(super) fn set_theme(&mut self, theme: ThemeChoice) -> Vec<Command> {
        if self.interface.theme == theme {
            return Vec::new();
        }
        self.interface.theme = theme;
        vec![Command::SaveInterface(self.interface)]
    }

    pub(super) fn set_language(&mut self, language: LanguageChoice) -> Vec<Command> {
        if self.interface.language == language {
            return Vec::new();
        }
        self.interface.language = language;
        vec![Command::SaveInterface(self.interface)]
    }

    /// Langue du système, telle que le système la rend (F186).
    pub(super) fn system_language(&mut self, locale: &str) {
        self.system_lang = Lang::from_locale(locale);
    }

    /// Apparence du système, au lancement et à chacun de ses changements
    /// (F162).
    pub(super) fn system_appearance_changed(&mut self, appearance: Appearance) -> Vec<Command> {
        self.system_appearance = appearance;
        Vec::new()
    }
}
