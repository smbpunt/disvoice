//! Pencil and two presses, whatever the list (F568, F569).

use super::{Lang, en, fr};

/// Text of the gestures of the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureLabel {
    /// What was being renamed no longer exists: banner (F568).
    NameGone,
    /// Its server was away when the field was left (F568, F579).
    NameUnsaved,
    /// Beside a trash, or in place of a text, after the first press (F569).
    DeleteQuestion,
}

impl GestureLabel {
    /// Text in the language asked for.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::gestures::label(self),
            Lang::En => en::gestures::label(self),
        }
    }
}
