//! Libellés des réglages de la chaîne audio (F20, F99, F126) et de
//! l'onglet « Audio et micro » (F22, F60, F62, F127).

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
    /// Titre du mode d'activation, en capitales.
    ActivationTitle,
    /// Titre de la réduction de bruit, en capitales (F126).
    NoiseReductionTitle,
    /// Case de l'annulation d'écho (F62).
    EchoCancellation,
    /// Case des sons d'interface (F60).
    InterfaceSounds,
    /// Explication sous le niveau du micro (F20).
    LevelHint,
    /// Niveau du micro indisponible.
    LevelUnavailable,
    /// Titre du test du micro, en capitales (F127).
    MicTestTitle,
    /// Périphériques en cours de recherche (F22).
    SearchingDevices,
    /// Liste des micros.
    InputDevices,
    /// Liste des sorties.
    OutputDevices,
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
