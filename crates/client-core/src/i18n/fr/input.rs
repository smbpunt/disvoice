//! Touches et raccourcis, en français.

use crate::i18n::input::{InputLabel, InputText, NamedKey};
use crate::input::{ModifierKey, MouseButton, ShortcutAction, ShortcutLine};

pub(crate) fn text(text: InputText) -> String {
    match text {
        InputText::TakenBy(line) => {
            format!("Déjà utilisé par « {} »", label(InputLabel::Line(line)))
        }
    }
}

pub(crate) fn label(label: InputLabel) -> &'static str {
    match label {
        InputLabel::Mouse(MouseButton::Right) => "Clic droit",
        InputLabel::Mouse(MouseButton::Middle) => "Clic du milieu",
        InputLabel::Mouse(MouseButton::Back) => "Souris : précédent",
        InputLabel::Mouse(MouseButton::Forward) => "Souris : suivant",
        InputLabel::Key(NamedKey::Space) => "Espace",
        InputLabel::Key(NamedKey::Enter) => "Entrée",
        InputLabel::Key(NamedKey::Tab) => "Tab",
        InputLabel::Key(NamedKey::Backspace) => "Retour arrière",
        InputLabel::Key(NamedKey::Control) => "Ctrl",
        InputLabel::Key(NamedKey::Alt) => "Alt",
        InputLabel::Key(NamedKey::Shift) => "Maj",
        InputLabel::Key(NamedKey::Command) => "Cmd",
        InputLabel::PcModifier(ModifierKey::Control) => "Ctrl",
        InputLabel::PcModifier(ModifierKey::Alt) => "Alt",
        InputLabel::PcModifier(ModifierKey::Shift) => "Maj",
        InputLabel::PcModifier(ModifierKey::Command) => "Win",
        InputLabel::Line(ShortcutLine::PushToTalk) => "Push-to-talk",
        InputLabel::Line(ShortcutLine::PrioritySpeaker) => "Parole prioritaire",
        InputLabel::Line(ShortcutLine::Toggle(ShortcutAction::ToggleMic)) => {
            "Couper ou rétablir le micro"
        }
        InputLabel::Line(ShortcutLine::Toggle(ShortcutAction::ToggleDeafen)) => {
            "Couper ou rétablir le son"
        }
    }
}
