//! Labels of the audio chain settings (F20, F99, F126) and of the "Audio
//! and microphone" tab (F22, F60, F62, F127, F446).

use super::{Lang, en, fr};
use crate::audio::{Activation, NoiseReduction};

/// Label of an audio setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioLabel {
    /// Microphone activation mode.
    Activation(Activation),
    /// Noise reduction level.
    Noise(NoiseReduction),
    /// Warning under "Advanced" (F126).
    #[cfg(feature = "deepfilter")]
    AdvancedCaveat,
    /// Title of the activation mode, in capitals.
    ActivationTitle,
    /// Title of the noise reduction, in capitals (F126).
    NoiseReductionTitle,
    /// Echo cancellation checkbox (F62).
    EchoCancellation,
    /// Interface sounds checkbox (F60).
    InterfaceSounds,
    /// Closed microphone alert checkbox (F446).
    UnheardAlert,
    /// Checkbox under it: also with push-to-talk (F446).
    UnheardPushToTalk,
    /// Explanation under the microphone level (F20).
    LevelHint,
    /// Microphone level unavailable.
    LevelUnavailable,
    /// Title of the microphone test, in capitals (F127).
    MicTestTitle,
    /// Devices being looked for (F22).
    SearchingDevices,
    /// List of the microphones.
    InputDevices,
    /// List of the outputs.
    OutputDevices,
}

impl AudioLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::audio::label(self),
            Lang::En => en::audio::label(self),
        }
    }
}
