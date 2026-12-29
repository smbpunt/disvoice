//! Interface sounds (F58, F59, F115, F135 to F138): short waveforms
//! generated in code (no audio file), one per event,
//! computed once at engine creation, then added to the local
//! mix by the processing thread. They never go through
//! the encoder: nothing is sent to the others. Outside voice, a sound is
//! played alone (see `cue_output`).
//!
//! Each sound is a short melody of two or three notes, all of the
//! same total duration; no two events ever have the same melody
//! (F138). Each sound belongs to one category of the settings (F357,
//! see [`category`]). Whether a sound is played is decided by a single
//! rule, outside the player (`cue_allowed`, in the application model).

mod category;
mod switches;

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

pub use category::CueCategory;
pub(crate) use switches::CueSwitches;

use super::SAMPLE_RATE;
use super::settings::{CueVolume, MuteState};

/// Interface sound: one per event (F138).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    /// Arrival in the channel: two rising notes.
    Joined,
    /// Departure from the channel: two falling notes.
    Left,
    /// Message that mentions me (F115): two high rising notes.
    Mention,
    /// Moved by an admin into my channel (F135, F136).
    MovedIn,
    /// Moved by an admin out of my channel (F136).
    MovedOut,
    /// Microphone muted by an admin (F135, F136).
    AdminMuted,
    /// Microphone restored by an admin (F135, F136).
    AdminUnmuted,
    /// Removed from voice by an admin, or channel became restricted (F135, F136).
    Removed,
    /// Kicked from the server (F135, F136).
    Kicked,
    /// Banned from the server (F135, F136).
    Banned,
    /// Screen share started in my channel (F136).
    ShareStarted,
    /// Screen share stopped by an admin (F135, F136), or because its window
    /// closed (F555): never by its sharer.
    ShareInterrupted,
    /// Webcam turned on in my channel (F483).
    WebcamStarted,
    /// Video launched in my channel, where nothing played (F554).
    VideoLaunched,
    /// Made admin (F135).
    Promoted,
    /// Admin role removed (F135).
    Demoted,
    /// My microphone muted by my toggle (F137).
    MicMuted,
    /// My microphone restored by my toggle (F137).
    MicUnmuted,
    /// My headset muted by my toggle (F137): the only sound played with the headset muted.
    Deafened,
    /// My headset restored by my toggle (F137).
    Undeafened,
    /// An admin changed my profile: nickname, tagline, link or picture
    /// (F134, F135, V1.7).
    ProfileModerated,
    /// Message of a direct conversation that notifies me (F360).
    DirectMessage,
    /// Ordinary message of a channel set to "All" (F360): more discreet,
    /// at half the level of the others.
    Message,
    /// I speak and nobody hears me (F445): microphone closed.
    Unheard,
}

impl CueKind {
    /// All the sounds, in the order of their declaration.
    pub(crate) const ALL: [CueKind; 24] = [
        Self::Joined,
        Self::Left,
        Self::Mention,
        Self::MovedIn,
        Self::MovedOut,
        Self::AdminMuted,
        Self::AdminUnmuted,
        Self::Removed,
        Self::Kicked,
        Self::Banned,
        Self::ShareStarted,
        Self::ShareInterrupted,
        Self::WebcamStarted,
        Self::VideoLaunched,
        Self::Promoted,
        Self::Demoted,
        Self::MicMuted,
        Self::MicUnmuted,
        Self::Deafened,
        Self::Undeafened,
        Self::ProfileModerated,
        Self::DirectMessage,
        Self::Message,
        Self::Unheard,
    ];

    /// Rank in [`Self::ALL`].
    fn index(self) -> usize {
        self as usize
    }

    /// Is the sound played with the headset muted (F138)? Only "Headset muted".
    pub(crate) fn plays_when_deafened(self) -> bool {
        self == Self::Deafened
    }

    /// Can the sound be heard in this headset state (F138)? Headset open,
    /// or "Headset muted" itself. The same rule decides a sound
    /// (`cue_allowed`), drops a sound waiting for the audio chain and
    /// silences the one in progress when the headset is muted.
    pub(crate) fn heard_with(self, mute: MuteState) -> bool {
        mute.plays() || self.plays_when_deafened()
    }

    /// Notes of the melody, in Hz.
    fn melody(self) -> &'static [f32] {
        match self {
            Self::Joined => &[B4, FS5],
            Self::Left => &[FS5, B4],
            Self::Mention => &[FS5, B5],
            Self::MovedIn => &[B4, DS5, FS5],
            Self::MovedOut => &[FS5, DS5, B4],
            Self::AdminMuted => &[CS5, FS4],
            Self::AdminUnmuted => &[FS4, CS5],
            Self::Removed => &[FS5, FS5, B4],
            Self::Kicked => &[B5, FS5, B4],
            Self::Banned => &[FS4, FS4, FS4],
            Self::ShareStarted => &[CS5, GS5, CS6],
            Self::ShareInterrupted => &[CS6, GS5, CS5],
            Self::WebcamStarted => &[E5, E5, B5],
            Self::VideoLaunched => &[E5, GS5, CS6],
            Self::Promoted => &[B4, FS5, B5],
            Self::Demoted => &[B5, B5, FS5],
            Self::MicMuted => &[E5, B4],
            Self::MicUnmuted => &[B4, E5],
            Self::Deafened => &[GS5, CS5],
            Self::Undeafened => &[CS5, GS5],
            Self::ProfileModerated => &[E5, GS5, E5],
            Self::DirectMessage => &[DS5, FS5, B5],
            Self::Message => &[GS5, CS6],
            Self::Unheard => &[CS6, CS5, CS6],
        }
    }

    /// Level of the sound, relative to the others (F360): "Message" is
    /// played at half of it.
    fn level(self) -> f32 {
        match self {
            Self::Message => 0.5,
            Self::Joined
            | Self::Left
            | Self::Mention
            | Self::MovedIn
            | Self::MovedOut
            | Self::AdminMuted
            | Self::AdminUnmuted
            | Self::Removed
            | Self::Kicked
            | Self::Banned
            | Self::ShareStarted
            | Self::ShareInterrupted
            | Self::WebcamStarted
            | Self::VideoLaunched
            | Self::Promoted
            | Self::Demoted
            | Self::MicMuted
            | Self::MicUnmuted
            | Self::Deafened
            | Self::Undeafened
            | Self::ProfileModerated
            | Self::DirectMessage
            | Self::Unheard => 1.0,
        }
    }
}

/// Samples per millisecond, at 48 kHz.
const PER_MS: usize = SAMPLE_RATE as usize / 1000;

/// Duration of each note of a two-note melody, in ms.
const NOTE_MS: usize = 70;

/// Silence between two notes of a two-note melody, in ms.
const GAP_MS: usize = 15;

/// Duration of each note of a three-note melody, in ms: same total duration
/// as with two notes.
const SHORT_NOTE_MS: usize = 45;

/// Silence between two notes of a three-note melody, in ms.
const SHORT_GAP_MS: usize = 10;

/// Rise at the start of a note, in ms: avoids the attack click.
const ATTACK_MS: usize = 5;

/// Fade-out at the end of a note, in ms.
const RELEASE_MS: usize = 30;

/// Notes used, in Hz (equal temperament, A4 at 440 Hz).
const FS4: f32 = 369.99;
const B4: f32 = 493.88;
const CS5: f32 = 554.37;
const DS5: f32 = 622.25;
const E5: f32 = 659.26;
const FS5: f32 = 739.99;
const GS5: f32 = 830.61;
const B5: f32 = 987.77;
const CS6: f32 = 1108.73;

/// Peak of a sound at 100%: under the limiter's knee, it passes intact
/// when nobody is speaking.
const PEAK: f32 = 0.5;

/// Length of a sound, in samples at 48 kHz (155 ms), whichever it is.
pub(crate) const CUE_SAMPLES: usize = (2 * NOTE_MS + GAP_MS) * PER_MS;

/// Waveforms of all the sounds, computed once, filed in
/// the order of [`CueKind::ALL`].
struct CueBank {
    waveforms: Box<[Box<[f32]>]>,
}

impl CueBank {
    fn new() -> Self {
        Self {
            waveforms: CueKind::ALL.into_iter().map(waveform).collect(),
        }
    }

    fn samples(&self, kind: CueKind) -> &[f32] {
        self.waveforms
            .get(kind.index())
            .map(|samples| &samples[..])
            .unwrap_or_default()
    }
}

/// Waveform of a sound, at 48 kHz, peak [`PEAK`] times its level,
/// [`CUE_SAMPLES`] long.
pub(crate) fn waveform(kind: CueKind) -> Box<[f32]> {
    melody_at(kind.melody(), PEAK * kind.level())
}

/// Waveform of a melody, at 48 kHz, peak `peak`, [`CUE_SAMPLES`] long.
fn melody_at(melody: &[f32], peak: f32) -> Box<[f32]> {
    let (note_ms, gap_ms) = match melody.len() {
        2 => (NOTE_MS, GAP_MS),
        _ => (SHORT_NOTE_MS, SHORT_GAP_MS),
    };
    let mut samples = Vec::with_capacity(CUE_SAMPLES);
    for (rank, frequency) in melody.iter().enumerate() {
        if rank > 0 {
            samples.extend(std::iter::repeat_n(0.0, gap_ms * PER_MS));
        }
        samples.extend(note(*frequency, note_ms * PER_MS, peak));
    }
    samples.resize(CUE_SAMPLES, 0.0);
    samples.into_boxed_slice()
}

/// A note of `len` samples, of peak `peak`: fundamental and two harmonics
/// (softer timbre than a pure sine), under a rising then
/// fading envelope.
fn note(frequency: f32, len: usize, peak: f32) -> impl Iterator<Item = f32> {
    (0..len).map(move |index| {
        let attack = index as f32 / (ATTACK_MS * PER_MS) as f32;
        let release = (len - 1 - index) as f32 / (RELEASE_MS * PER_MS) as f32;
        let envelope = attack.min(release).min(1.0);
        let phase = TAU * frequency * index as f32 / SAMPLE_RATE as f32;
        let timbre = (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) / 1.75;
        peak * envelope * timbre
    })
}

/// Sound player, held by the receive chain. It allocates only at its
/// creation. It plays what it is asked: the model has already decided
/// (`cue_allowed`), or the user asked to listen (F359).
pub(crate) struct CuePlayer {
    bank: CueBank,
    volume: CueVolume,
    /// Sound in progress and position in its waveform.
    playing: Option<(CueKind, usize)>,
}

impl CuePlayer {
    pub(crate) fn new(volume: CueVolume) -> Self {
        Self {
            bank: CueBank::new(),
            volume,
            playing: None,
        }
    }

    /// Volume of the sounds (F60).
    pub(crate) fn set_volume(&mut self, volume: CueVolume) {
        self.volume = volume;
    }

    /// Starts a sound from its beginning; it replaces the current one.
    pub(crate) fn start(&mut self, kind: CueKind) {
        self.playing = Some((kind, 0));
    }

    /// Interrupts the current sound.
    pub(crate) fn stop(&mut self) {
        self.playing = None;
    }

    /// Headset muted (F138): the current sound goes quiet, except "Headset muted"
    /// itself, which plays in full.
    pub(crate) fn deafen(&mut self) {
        if self
            .playing
            .is_some_and(|(kind, _)| !kind.heard_with(MuteState::Deafened))
        {
            self.stop();
        }
    }

    /// Is a sound in progress?
    pub(crate) fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Adds to the mix the rest of the current sound, at its volume.
    pub(crate) fn add_to(&mut self, mix: &mut [f32]) {
        let Some((kind, position)) = self.playing else {
            return;
        };
        let samples = self.bank.samples(kind);
        let rest = samples.get(position..).unwrap_or_default();
        let factor = self.volume.factor();
        for (out, sample) in mix.iter_mut().zip(rest) {
            *out += sample * factor;
        }
        let next = position + mix.len();
        self.playing = (next < samples.len()).then_some((kind, next));
    }
}

#[cfg(test)]
mod tests;
