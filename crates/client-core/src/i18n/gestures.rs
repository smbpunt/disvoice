//! Pencil and two presses, whatever the list (F568, F569).

use super::{Lang, en, fr};

/// Text of the gestures of the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureLabel {
    /// What was being renamed no longer exists: banner (F568).
    NameGone,
    /// I may no longer change the nickname being typed: banner (F601).
    NameRefused,
    /// The same for the name of a group I manage, without seeing the members
    /// any more: banner (F603).
    GroupNameRefused,
    /// Its server was away when the field was left (F568, F579).
    NameUnsaved,
    /// Beside a trash, or in place of a text, after the first press (F569).
    DeleteQuestion,
    /// The same, for what is taken away rather than deleted (F570).
    RemoveQuestion,
    /// "Empty the queue", after the first press (F562).
    ClearQuestion,
    /// "Stop everything", after the first press (F562).
    StopQuestion,
    /// Beside the icon that kicks, after the first press (F570).
    KickQuestion,
    /// "Make public", after the first press (F570).
    MakePublicQuestion,
    /// What "Make public" loses.
    MakePublicHint,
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
