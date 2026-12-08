//! Dates, heures et nombres selon la langue (F188) : « 27/11/2026 21:40 »
//! et « 11/27/2026 9:40 PM », « 42 % » et « 42% ».

use super::{Lang, en, fr};

/// Motif ou texte fixe des dates et des nombres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatText {
    /// Motif `chrono` d'une date avec l'heure.
    DateTimePattern,
    /// Date impossible à afficher.
    UnknownDate,
}

impl FormatText {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::format::text(self),
            Lang::En => en::format::text(self),
        }
    }
}

/// Pourcentage : « 42 % » en français, « 42% » en anglais.
pub(crate) fn percent(lang: Lang, value: f32) -> String {
    match lang {
        Lang::Fr => fr::format::percent(value),
        Lang::En => en::format::percent(value),
    }
}
