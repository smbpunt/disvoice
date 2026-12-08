//! Onglet « Raccourcis » (F142 à F145) : une ligne par action, dans
//! l'ordre de l'onglet, avec le raccourci choisi, la saisie en cours et son
//! refus éventuel, et le refus d'écoute du système (F103). « Modifier » et
//! « Effacer » envoient [`Intent::EditShortcut`] et [`Intent::ClearShortcut`]
//! avec la ligne.

use super::super::model::AppModel;
use super::super::panels::settings::ShortcutsPanel;
use crate::i18n::{Lang, SettingsLabel, SettingsText};
use crate::input::{InputError, KeyboardStyle, ShortcutLine};

#[cfg(doc)]
use super::super::intent::Intent;

/// Ligne des raccourcis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRowView {
    /// Ligne ; son nom est [`ShortcutLine::text`].
    pub line: ShortcutLine,
    /// Raccourci choisi, tel qu'il s'affiche (« F13 », « ⌘⇧M »,
    /// « Ctrl+Maj+D »…) ; « Aucune » s'il est effacé.
    pub shortcut: String,
    /// En attente d'une touche pour cette ligne : l'interface transmet la
    /// prochaine touche ou le prochain bouton de souris, et les
    /// modificateurs tenus.
    pub capturing: bool,
    /// Libellé du bouton de saisie : « Modifier », ou « Appuyez… »
    /// pendant la saisie.
    pub button: String,
    /// Refus pendant la saisie (« Déjà utilisé par « … » »…).
    pub error: Option<String>,
    /// Ce qui s'affiche sous la ligne pendant la saisie : le refus, sinon
    /// la consigne.
    pub hint: Option<String>,
}

/// Onglet « Raccourcis ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutsView {
    /// Les trois lignes, dans l'ordre de [`ShortcutLine::ALL`].
    pub rows: Vec<ShortcutRowView>,
    /// L'écoute du système a refusé la touche de push-to-talk ou les
    /// raccourcis du micro et du casque (F103, F145).
    pub unavailable: Option<InputError>,
    /// Explication du refus, avec le texte de F103.
    pub notice: Option<String>,
    /// Le système refuse la lecture des touches : l'interface propose
    /// d'ouvrir ses réglages (F103).
    pub system_settings: bool,
}

impl ShortcutsView {
    /// Une ligne attend-elle une touche ?
    pub fn capturing(&self) -> bool {
        self.rows.iter().any(|row| row.capturing)
    }
}

/// Lignes des raccourcis, sur le clavier de ce système.
pub(super) fn view(model: &AppModel, panel: &ShortcutsPanel) -> ShortcutsView {
    let style = KeyboardStyle::current();
    let lang = model.lang();
    let capturing = panel.capture.line();
    let rows = ShortcutLine::ALL
        .into_iter()
        .map(|line| {
            let shortcut = shortcut_text(model, line, style, lang);
            let this = capturing == Some(line);
            let error = panel
                .capture_error
                .as_ref()
                .filter(|_| this)
                .map(|error| error.text(lang).to_owned());
            ShortcutRowView {
                line,
                shortcut,
                capturing: this,
                button: if this {
                    SettingsLabel::Pressing
                } else {
                    SettingsLabel::Modify
                }
                .text(lang)
                .to_owned(),
                hint: this.then(|| {
                    error
                        .clone()
                        .unwrap_or_else(|| SettingsLabel::CaptureHint.text(lang).to_owned())
                }),
                error,
            }
        })
        .collect();
    let unavailable = model
        .input_error
        .clone()
        .or_else(|| model.shortcut_error.clone());
    ShortcutsView {
        rows,
        notice: unavailable
            .clone()
            .map(|error| SettingsText::InputProblem(error).text(lang)),
        system_settings: capturing.is_none() && unavailable == Some(InputError::PermissionDenied),
        unavailable,
    }
}

/// Touche ou raccourci d'une ligne, sur le clavier de ce système ; absent :
/// « Aucune ».
fn shortcut_text(model: &AppModel, line: ShortcutLine, style: KeyboardStyle, lang: Lang) -> String {
    match line {
        ShortcutLine::PushToTalk => model.prefs.push_to_talk.as_ref().map(|key| key.text(lang)),
        ShortcutLine::Toggle(action) => model
            .prefs
            .shortcuts
            .get(action)
            .map(|shortcut| shortcut.text(style, lang)),
    }
    .unwrap_or_else(|| SettingsLabel::NoKey.text(lang).to_owned())
}
