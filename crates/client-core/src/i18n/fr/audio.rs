//! Audio settings, in French.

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
        AudioLabel::ActivationTitle => "MODE D'ACTIVATION",
        AudioLabel::NoiseReductionTitle => "RÉDUCTION DE BRUIT",
        AudioLabel::EchoCancellation => "Annulation d'écho",
        AudioLabel::InterfaceSounds => "Sons d'interface",
        AudioLabel::UnheardAlert => "Alerte micro coupé",
        AudioLabel::UnheardPushToTalk => "Aussi en push-to-talk",
        AudioLabel::LevelHint => {
            "Parlez : la barre passe au vert au-dessus du seuil (trait blanc)."
        }
        AudioLabel::LevelUnavailable => "Niveau du micro indisponible (chaîne audio arrêtée).",
        AudioLabel::MicTestTitle => "TESTER MON MICRO",
        AudioLabel::SearchingDevices => "Recherche des périphériques…",
        AudioLabel::InputDevices => "Micro",
        AudioLabel::OutputDevices => "Sortie",
    }
}
