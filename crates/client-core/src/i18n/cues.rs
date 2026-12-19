//! Labels of the interface sounds in the "Audio and microphone" tab
//! (F357 to F359): categories, sounds and "Listen".

use super::{Lang, en, fr};
use crate::audio::{CueCategory, CueKind};

/// Label of the list of the interface sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueLabel {
    /// Title of a category, with its switch (F357, F358).
    Category(CueCategory),
    /// Name of a sound, with its switch (F357).
    Cue(CueKind),
    /// "Listen" button of a sound (F359).
    Listen,
}

impl CueLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::cues::label(self),
            Lang::En => en::cues::label(self),
        }
    }
}
