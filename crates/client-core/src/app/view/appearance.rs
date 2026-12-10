//! "Appearance" tab (F161, F186, F216): "Theme" and "Language",
//! each with its choices, in the displayed language, then the "Notify
//! me when someone replies to my messages" checkbox.

use super::super::intent::{Intent, SettingsTab};
use super::super::interface_prefs::ThemeChoice;
use super::super::model::AppModel;
use crate::i18n::{LanguageChoice, SettingsLabel};

/// A choice of the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceOption {
    /// Label ("System", "Light"...).
    pub label: String,
    /// Choix actuel.
    pub selected: bool,
    /// Action sent on click.
    pub intent: Intent,
}

/// Onglet « Apparence ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceView {
    /// Tab title.
    pub title: String,
    /// "Theme".
    pub theme_title: String,
    /// "System", "Light", "Dark".
    pub themes: Vec<AppearanceOption>,
    /// « Langue ».
    pub language_title: String,
    /// "System", "Français", "English".
    pub languages: Vec<AppearanceOption>,
    /// "Notify me when someone replies to my messages" (F216), for lack
    /// of a notifications tab.
    pub reply_notice: super::ReplyNoticeView,
}

pub(super) fn view(model: &AppModel) -> AppearanceView {
    let lang = model.lang();
    let chosen = model.interface;
    AppearanceView {
        title: SettingsTab::Appearance.text(lang).to_owned(),
        theme_title: SettingsLabel::ThemeTitle.text(lang).to_owned(),
        themes: ThemeChoice::ALL
            .into_iter()
            .map(|theme| AppearanceOption {
                label: SettingsLabel::Theme(theme).text(lang).to_owned(),
                selected: chosen.theme == theme,
                intent: Intent::SetTheme(theme),
            })
            .collect(),
        language_title: SettingsLabel::LanguageTitle.text(lang).to_owned(),
        languages: LanguageChoice::ALL
            .into_iter()
            .map(|language| AppearanceOption {
                label: SettingsLabel::Language(language).text(lang).to_owned(),
                selected: chosen.language == language,
                intent: Intent::SetLanguage(language),
            })
            .collect(),
        reply_notice: super::replies::notice(model),
    }
}
