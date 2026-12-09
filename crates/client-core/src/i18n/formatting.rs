//! Mise en forme des messages (F190 à F202) : réglage d'un canal, dans
//! l'administration (F199), et nom de sa requête dans un refus.

use disvoice_protocol::ChannelFormatting;

use super::{Lang, en, fr};

/// Libellé de la mise en forme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormattingLabel {
    /// Réglage d'un canal, avec sa valeur (F199).
    Setting(ChannelFormatting),
    /// Requête qui change le réglage, nommée dans un refus.
    Request,
}

impl FormattingLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::formatting::label(self),
            Lang::En => en::formatting::label(self),
        }
    }
}
