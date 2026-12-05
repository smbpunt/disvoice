//! Raccourcis affichés (F142 à F145) : une ligne par action, dans l'ordre
//! de l'onglet « Raccourcis », avec le raccourci choisi, la saisie en cours
//! et son refus éventuel. « Modifier » et « Effacer » envoient
//! [`Intent::EditShortcut`] et [`Intent::ClearShortcut`] avec la ligne.

use super::super::model::AppModel;
use super::super::panels::settings::AudioPanel;
use crate::input::{InputError, KeyboardStyle, ShortcutLine};

#[cfg(doc)]
use super::super::intent::Intent;

/// Ligne des raccourcis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRowView {
    /// Ligne ; son nom est [`ShortcutLine::label`].
    pub line: ShortcutLine,
    /// Raccourci choisi, tel qu'il s'affiche (« F13 », « ⌘⇧M »,
    /// « Ctrl+Maj+D »…) ; `None` s'il est effacé.
    pub shortcut: Option<String>,
    /// En attente d'une touche pour cette ligne : l'interface transmet la
    /// prochaine touche ou le prochain bouton de souris, et les
    /// modificateurs tenus.
    pub capturing: bool,
    /// Refus pendant la saisie (« Déjà utilisé par « … » »…).
    pub error: Option<String>,
}

/// Raccourcis, pour l'onglet « Raccourcis ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutsView {
    /// Les trois lignes, dans l'ordre de [`ShortcutLine::ALL`].
    pub rows: Vec<ShortcutRowView>,
    /// L'écoute du système a refusé les raccourcis du micro ou du casque
    /// (F103, F145) : la raison, sans texte arrêté par la spec.
    pub unavailable: Option<InputError>,
}

impl ShortcutsView {
    /// Une ligne attend-elle une touche ?
    pub fn capturing(&self) -> bool {
        self.rows.iter().any(|row| row.capturing)
    }
}

/// Lignes des raccourcis, sur le clavier de ce système.
pub(super) fn view(model: &AppModel, panel: &AudioPanel) -> ShortcutsView {
    let style = KeyboardStyle::current();
    let capturing = panel.capture.line();
    let rows = ShortcutLine::ALL
        .into_iter()
        .map(|line| {
            let shortcut = match line {
                ShortcutLine::PushToTalk => {
                    model.prefs.push_to_talk.as_ref().map(|key| key.label())
                }
                ShortcutLine::Toggle(action) => model
                    .prefs
                    .shortcuts
                    .get(action)
                    .map(|shortcut| shortcut.label(style)),
            };
            let this = capturing == Some(line);
            ShortcutRowView {
                line,
                shortcut,
                capturing: this,
                error: panel.capture_error.clone().filter(|_| this),
            }
        })
        .collect();
    ShortcutsView {
        rows,
        unavailable: model.shortcut_error.clone(),
    }
}
