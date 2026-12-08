//! Libellés des touches, boutons et raccourcis (F100, F142, F144).

use super::{Lang, en, fr};
use crate::input::{ModifierKey, MouseButton, ShortcutLine};

/// Touche du clavier qui a un nom à traduire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedKey {
    /// Barre d'espace.
    Space,
    /// Entrée.
    Enter,
    /// Tabulation.
    Tab,
    /// Retour arrière.
    Backspace,
    /// Ctrl, seul.
    Control,
    /// Alt, seul.
    Alt,
    /// Maj, seule.
    Shift,
    /// Cmd, seul.
    Command,
}

/// Libellé court d'une entrée de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputLabel {
    /// Bouton de souris.
    Mouse(MouseButton),
    /// Touche nommée.
    Key(NamedKey),
    /// Modificateur dans un raccourci, sur un clavier de PC (« Ctrl+Maj+M »).
    PcModifier(ModifierKey),
    /// Ligne de l'onglet « Raccourcis ».
    Line(ShortcutLine),
}

impl InputLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::input::label(self),
            Lang::En => en::input::label(self),
        }
    }
}

/// Phrase sur une entrée de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputText {
    /// Raccourci refusé, déjà pris par une autre ligne (F145).
    TakenBy(ShortcutLine),
}

impl InputText {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::input::text(self),
            Lang::En => en::input::text(self),
        }
    }
}
