//! "Shortcuts" tab (F142 to F145): one row per action, in
//! tab order, with the chosen shortcut, the input in progress and its
//! possible refusal, and the system's refusal to listen (F103). "Edit" and
//! "Clear" send [`Intent::EditShortcut`] and [`Intent::ClearShortcut`]
//! with the row.

use super::super::model::AppModel;
use super::super::panels::settings::ShortcutsPanel;
use super::super::states::ServerStates;
use crate::i18n::{Lang, SettingsLabel, SettingsText};
use crate::input::{InputError, KeyboardStyle, ShortcutLine};

#[cfg(doc)]
use super::super::intent::Intent;

/// Shortcuts row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRowView {
    /// Row; its name is [`ShortcutLine::text`].
    pub line: ShortcutLine,
    /// Chosen shortcut, as displayed ("F13", "⌘⇧M",
    /// "Ctrl+Shift+D"…); "None" if cleared.
    pub shortcut: String,
    /// Waiting for a key for this row: the interface passes on the
    /// next key or the next mouse button, and the held
    /// modifiers.
    pub capturing: bool,
    /// Label of the input button: "Edit", or "Press…"
    /// during input.
    pub button: String,
    /// Refusal during input ("Already used by "…"" …).
    pub error: Option<String>,
    /// What is displayed under the row during input: the refusal, otherwise
    /// the instruction.
    pub hint: Option<String>,
}

/// "Shortcuts" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutsView {
    /// The rows, in the order of [`ShortcutLine::ALL`]; the priority speaker
    /// one only for an admin of a server (F432).
    pub rows: Vec<ShortcutRowView>,
    /// The system's listening refused a key or the microphone and
    /// headset shortcuts (F103, F145).
    pub unavailable: Option<InputError>,
    /// Explanation of the refusal, with the text of F103.
    pub notice: Option<String>,
    /// The system refuses to read keys: the interface offers
    /// to open its settings (F103).
    pub system_settings: bool,
}

impl ShortcutsView {
    /// Is a row waiting for a key?
    pub fn capturing(&self) -> bool {
        self.rows.iter().any(|row| row.capturing)
    }
}

/// Shortcut rows, on this system's keyboard.
pub(super) fn view(
    model: &AppModel,
    panel: &ShortcutsPanel,
    states: &dyn ServerStates,
) -> ShortcutsView {
    let style = KeyboardStyle::current();
    let lang = model.lang();
    let capturing = panel.capture.line();
    let rows = ShortcutLine::ALL
        .into_iter()
        // A row waiting for a key stays: the input would go on unseen.
        .filter(|line| match line {
            ShortcutLine::PrioritySpeaker => {
                capturing == Some(*line) || model.priority_somewhere(states)
            }
            ShortcutLine::PushToTalk | ShortcutLine::Toggle(_) => true,
        })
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

/// Key or shortcut of a row, on this system's keyboard; absent:
/// "None".
fn shortcut_text(model: &AppModel, line: ShortcutLine, style: KeyboardStyle, lang: Lang) -> String {
    match line {
        ShortcutLine::PushToTalk => model.prefs.push_to_talk.as_ref().map(|key| key.text(lang)),
        ShortcutLine::PrioritySpeaker => model
            .prefs
            .priority_speaker
            .as_ref()
            .map(|key| key.text(lang)),
        ShortcutLine::Toggle(action) => model
            .prefs
            .shortcuts
            .get(action)
            .map(|shortcut| shortcut.text(style, lang)),
    }
    .unwrap_or_else(|| SettingsLabel::NoKey.text(lang).to_owned())
}
