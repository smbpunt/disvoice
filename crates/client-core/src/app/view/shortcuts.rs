//! Onglet « Raccourcis » (F142 à F145) : une ligne par action, dans
//! l'ordre de l'onglet, avec le raccourci choisi, la saisie en cours et son
//! refus éventuel, et le refus d'écoute du système (F103). « Modifier » et
//! « Effacer » envoient [`Intent::EditShortcut`] et [`Intent::ClearShortcut`]
//! avec la ligne.

use super::super::model::{AppModel, input_problem};
use super::super::panels::settings::ShortcutsPanel;
use crate::input::{InputError, KeyboardStyle, ShortcutLine};

#[cfg(doc)]
use super::super::intent::Intent;

/// Consigne pendant la saisie, la même pour chaque ligne (F100, F143).
const CAPTURE_HINT: &str = "Appuyez sur une touche ou un bouton de souris (Échap : annuler).";

/// Touche ou raccourci absent ou effacé.
pub(super) const NO_KEY: &str = "Aucune";

/// Ligne des raccourcis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRowView {
    /// Ligne ; son nom est [`ShortcutLine::label`].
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
            }
            .unwrap_or_else(|| NO_KEY.to_owned());
            let this = capturing == Some(line);
            let error = panel.capture_error.clone().filter(|_| this);
            ShortcutRowView {
                line,
                shortcut,
                capturing: this,
                button: if this { "Appuyez…" } else { "Modifier" }.to_owned(),
                hint: this.then(|| error.clone().unwrap_or_else(|| CAPTURE_HINT.to_owned())),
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
        notice: unavailable.as_ref().map(input_problem),
        system_settings: capturing.is_none() && unavailable == Some(InputError::PermissionDenied),
        unavailable,
    }
}
