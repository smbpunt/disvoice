//! Onglet « Apparence » (F161, F186, F216) : « Thème » et « Langue »,
//! chacun avec ses choix, dans la langue affichée, puis la case « Me
//! prévenir quand on répond à mes messages ».

use super::super::intent::{Intent, SettingsTab};
use super::super::interface_prefs::ThemeChoice;
use super::super::model::AppModel;
use crate::i18n::{LanguageChoice, SettingsLabel};

/// Un choix de l'onglet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceOption {
    /// Libellé (« Système », « Clair »…).
    pub label: String,
    /// Choix actuel.
    pub selected: bool,
    /// Action transmise au clic.
    pub intent: Intent,
}

/// Onglet « Apparence ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceView {
    /// Titre de l'onglet.
    pub title: String,
    /// « Thème ».
    pub theme_title: String,
    /// « Système », « Clair », « Sombre ».
    pub themes: Vec<AppearanceOption>,
    /// « Langue ».
    pub language_title: String,
    /// « Système », « Français », « English ».
    pub languages: Vec<AppearanceOption>,
    /// « Me prévenir quand on répond à mes messages » (F216), faute
    /// d'onglet de notifications.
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
