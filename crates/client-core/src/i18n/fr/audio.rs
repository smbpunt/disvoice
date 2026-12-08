//! Réglages audio, en français.

use crate::audio::{Activation, NoiseReduction};
use crate::i18n::audio::AudioLabel;

pub(crate) fn label(label: AudioLabel) -> &'static str {
    match label {
        AudioLabel::Activation(Activation::Voice) => "Activation vocale",
        AudioLabel::Activation(Activation::PushToTalk) => "Push-to-talk",
        AudioLabel::Noise(NoiseReduction::Off) => "Désactivée",
        AudioLabel::Noise(NoiseReduction::Standard) => "Standard",
        #[cfg(feature = "deepfilter")]
        AudioLabel::Noise(NoiseReduction::Advanced) => "Avancée",
        #[cfg(feature = "deepfilter")]
        AudioLabel::AdvancedCaveat => {
            "« Avancée » filtre mieux les bruits, mais peut ajouter de la latence."
        }
    }
}
