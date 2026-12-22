//! Touches et raccourcis, en anglais.

use crate::i18n::input::{InputLabel, InputText, NamedKey};
use crate::input::{ModifierKey, MouseButton, ShortcutAction, ShortcutLine};

pub(crate) fn text(text: InputText) -> String {
    match text {
        InputText::TakenBy(line) => format!("Already used by “{}”", label(InputLabel::Line(line))),
    }
}

pub(crate) fn label(label: InputLabel) -> &'static str {
    match label {
        InputLabel::Mouse(MouseButton::Right) => "Right click",
        InputLabel::Mouse(MouseButton::Middle) => "Middle click",
        InputLabel::Mouse(MouseButton::Back) => "Mouse: back",
        InputLabel::Mouse(MouseButton::Forward) => "Mouse: forward",
        InputLabel::Key(NamedKey::Space) => "Space",
        InputLabel::Key(NamedKey::Enter) => "Enter",
        InputLabel::Key(NamedKey::Tab) => "Tab",
        InputLabel::Key(NamedKey::Backspace) => "Backspace",
        InputLabel::Key(NamedKey::Control) => "Ctrl",
        InputLabel::Key(NamedKey::Alt) => "Alt",
        InputLabel::Key(NamedKey::Shift) => "Shift",
        InputLabel::Key(NamedKey::Command) => "Cmd",
        InputLabel::PcModifier(ModifierKey::Control) => "Ctrl",
        InputLabel::PcModifier(ModifierKey::Alt) => "Alt",
        InputLabel::PcModifier(ModifierKey::Shift) => "Shift",
        InputLabel::PcModifier(ModifierKey::Command) => "Win",
        InputLabel::Line(ShortcutLine::PushToTalk) => "Push-to-talk",
        InputLabel::Line(ShortcutLine::PrioritySpeaker) => "Priority speaker",
        InputLabel::Line(ShortcutLine::Toggle(ShortcutAction::ToggleMic)) => {
            "Mute or unmute the mic"
        }
        InputLabel::Line(ShortcutLine::Toggle(ShortcutAction::ToggleDeafen)) => {
            "Mute or unmute headphones"
        }
    }
}
