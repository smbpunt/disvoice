//! Audio settings, in English.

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
        AudioLabel::ActivationTitle => "ACTIVATION MODE",
        AudioLabel::NoiseReductionTitle => "NOISE REDUCTION",
        AudioLabel::EchoCancellation => "Echo cancellation",
        AudioLabel::InterfaceSounds => "Interface sounds",
        AudioLabel::UnheardAlert => "Muted mic alert",
        AudioLabel::UnheardPushToTalk => "Also with push-to-talk",
        AudioLabel::LevelHint => "Speak: the bar turns green above the threshold (white line).",
        AudioLabel::LevelUnavailable => "Mic level unavailable (audio engine stopped).",
        AudioLabel::MicTestTitle => "TEST MY MIC",
        AudioLabel::SearchingDevices => "Looking for devices…",
        AudioLabel::InputDevices => "Mic",
        AudioLabel::OutputDevices => "Output",
    }
}
