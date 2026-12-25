//! Orders of the engine to the processing thread.

use std::collections::BTreeMap;

use disvoice_protocol::{Bitrate, UserId};

use crate::audio::cue::CueKind;
use crate::audio::device::PlaybackLink;
use crate::audio::duck::Duck;
use crate::audio::gate::{AdminMute, PriorityRight};
use crate::audio::input_ring::CaptureLink;
use crate::audio::level::LevelDisplay;
use crate::audio::mic_test::MicTestAction;
use crate::audio::settings::{
    Activation, CueVolume, MicGain, MuteState, NoiseReduction, Toggle, UserVolume, VoiceThreshold,
};
use crate::audio::shares::HeardShares;
use crate::audio::unheard::UnheardSettings;

/// Engine order to the processing thread.
pub(crate) enum Command {
    Gain(MicGain),
    Threshold(VoiceThreshold),
    NoiseReduction(NoiseReduction),
    EchoCancellation(Toggle),
    Mute(MuteState),
    /// Voice activation or push-to-talk (F99).
    Activation(Activation),
    /// Microphone cut by an admin (F102).
    AdminMute(AdminMute),
    /// May the priority speaker key open the microphone (F431)?
    PriorityRight(PriorityRight),
    /// When to watch for a voice that nobody hears (F442, F446).
    Unheard(UnheardSettings),
    /// Is the microphone level shown (F20)?
    LevelDisplay(LevelDisplay),
    /// Another voice channel, the chain keeps running (F433, F444).
    ChannelChanged,
    /// Microphone test (F127).
    MicTest(MicTestAction),
    UserVolume(UserId, UserVolume),
    /// Whom a priority speaker lowers (F433).
    Duck(Duck),
    /// Shares heard, each at its own volume (F463).
    Shares(HeardShares),
    /// All the volumes, replaced at once.
    Volumes(BTreeMap<UserId, UserVolume>),
    Bitrate(Bitrate),
    /// New microphone, already open: the old one is closed.
    Input(CaptureLink),
    /// New speaker, already open: the old one is closed.
    Output(PlaybackLink),
    /// Interface sound to play locally (F58).
    Cue(CueKind),
    /// Volume of the interface sounds (F60).
    CueVolume(CueVolume),
    /// Stop as soon as the current sound has played: nothing is captured or
    /// sent any more, no voice is played any more.
    Finish,
    /// Immediate stop.
    Stop,
}
