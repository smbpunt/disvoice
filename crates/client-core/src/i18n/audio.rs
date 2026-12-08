//! Libellés des réglages de la chaîne audio (F20, F99, F126).

use super::{Lang, en, fr};
use crate::audio::{Activation, NoiseReduction};

/// Libellé d'un réglage audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioLabel {
    /// Mode d'activation du micro.
    Activation(Activation),
    /// Niveau de réduction de bruit.
    Noise(NoiseReduction),
    /// Mise en garde sous « Avancée » (F126).
    #[cfg(feature = "deepfilter")]
    AdvancedCaveat,
}

impl AudioLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::audio::label(self),
            Lang::En => en::audio::label(self),
        }
    }
}
