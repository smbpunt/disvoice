//! Réglages audio, en anglais.

use crate::audio::{Activation, NoiseReduction};
use crate::i18n::audio::AudioLabel;

pub(crate) fn label(label: AudioLabel) -> &'static str {
    match label {
        AudioLabel::Activation(Activation::Voice) => "Voice activity",
        AudioLabel::Activation(Activation::PushToTalk) => "Push-to-talk",
        AudioLabel::Noise(NoiseReduction::Off) => "Off",
        AudioLabel::Noise(NoiseReduction::Standard) => "Standard",
        #[cfg(feature = "deepfilter")]
        AudioLabel::Noise(NoiseReduction::Advanced) => "Advanced",
        #[cfg(feature = "deepfilter")]
        AudioLabel::AdvancedCaveat => "“Advanced” filters noise better, but may add latency.",
    }
}
