//! "Appearance" tab (F161, F162, F186): theme and language chosen,
//! kept in `interface.json`, and what the system says about them. The displayed language
//! and the applied theme are deduced from the choice and the system at
//! each screen: a change applies right away, without restarting.

use std::sync::Arc;

use disvoice_theme::Theme;

use super::super::command::Command;
use super::super::interface_prefs::{Appearance, InterfacePrefs, ThemeChoice};
use super::AppModel;
use crate::i18n::{Lang, LanguageChoice};

impl AppModel {
    /// Interface settings read back at launch, system language as the
    /// system returns it (F186) and system appearance (F162), before
    /// any message.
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

    /// Displayed language: the chosen one, or the system's (F186).
    pub(crate) fn lang(&self) -> Lang {
        self.interface.language.resolve(self.system_lang)
    }

    /// Applied theme: the chosen one, or the system's (F161, F162).
    pub(crate) fn theme(&self) -> Arc<Theme> {
        self.themes
            .shown(self.interface.theme, self.system_appearance)
    }

    /// The two themes "System" goes between (F162).
    pub(crate) fn system_themes(&self) -> [Arc<Theme>; 2] {
        self.themes.of_system()
    }

    /// An imported theme that cannot be read is not chosen (F504).
    pub(super) fn set_theme(&mut self, theme: ThemeChoice) -> Vec<Command> {
        if self.interface.theme == theme || !self.themes.offers(theme) {
            return Vec::new();
        }
        self.interface.theme = theme;
        self.forget_import_report(theme);
        let picture = self.themes.imported.follow(theme);
        let mut commands = vec![Command::SaveInterface(self.interface.clone())];
        commands.extend(picture.map(Command::ReadThemePicture));
        commands
    }

    /// "Fixed backdrop" (F498).
    pub(super) fn toggle_fixed_backdrop(&mut self) -> Vec<Command> {
        self.interface.fixed_backdrop = self.interface.fixed_backdrop.toggled();
        vec![Command::SaveInterface(self.interface.clone())]
    }

    pub(super) fn set_language(&mut self, language: LanguageChoice) -> Vec<Command> {
        if self.interface.language == language {
            return Vec::new();
        }
        self.interface.language = language;
        vec![Command::SaveInterface(self.interface.clone())]
    }

    /// System language, as the system returns it (F186).
    pub(super) fn system_language(&mut self, locale: &str) {
        self.system_lang = Lang::from_locale(locale);
    }

    /// System appearance, at launch and at each of its changes
    /// (F162).
    pub(super) fn system_appearance_changed(&mut self, appearance: Appearance) -> Vec<Command> {
        self.system_appearance = appearance;
        Vec::new()
    }
}
