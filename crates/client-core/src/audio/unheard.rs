//! "Nobody hears you" (F443, F444), pure type: counts the voice of someone
//! who speaks while their microphone is closed. It hears with voice
//! activation's own rule, hold included, on the processed level of each
//! block, and alerts once 1.5 s of voice add up over the last 3 s, only once
//! per cut.
//!
//! It has its own [`VoiceDetector`]: that of the transmit chain, which says
//! "speaking" to the server, knows nothing of this one. What comes out of
//! here is a local event and never leaves the machine (F447). Whether the
//! microphone is closed, and why, is the business of the microphone gate.

use disvoice_protocol::SpeakingState;

use super::gate::Silenced;
use super::level::Level;
use super::settings::{Toggle, VoiceThreshold};
use super::vad::VoiceDetector;

/// Blocks looked at: the last 3 s.
const WINDOW: usize = 300;

/// Blocks of voice among them that trigger the alert: 1.5 s.
const ENOUGH: usize = 150;

/// Is there someone to hear me in the voice channel?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Company {
    /// Nobody else, or no voice channel.
    Alone,
    Accompanied,
}

/// When to watch for a voice that nobody hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnheardSettings {
    /// Off: nothing is watched.
    pub(crate) alert: Toggle,
    /// Also when the push-to-talk key is simply not pressed.
    pub(crate) push_to_talk: Toggle,
    pub(crate) company: Company,
}

impl Default for UnheardSettings {
    /// Nothing to watch until the application says who is there.
    fn default() -> Self {
        Self {
            alert: Toggle::On,
            push_to_talk: Toggle::On,
            company: Company::Alone,
        }
    }
}

/// Someone has been speaking for a while and nobody hears them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unheard;

/// Is an alert still possible for the current cut?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alert {
    Armed,
    Given,
}

/// Voice counted during a cut.
#[derive(Debug)]
pub(crate) struct UnheardDetector {
    settings: UnheardSettings,
    detector: VoiceDetector,
    /// The last blocks: voice or not. Circular, `next` being the oldest.
    window: [bool; WINDOW],
    next: usize,
    /// Blocks of voice in the window.
    voiced: usize,
    alert: Alert,
}

impl UnheardDetector {
    pub(crate) fn new(threshold: VoiceThreshold) -> Self {
        Self {
            settings: UnheardSettings::default(),
            detector: VoiceDetector::new(threshold),
            window: [false; WINDOW],
            next: 0,
            voiced: 0,
            alert: Alert::Armed,
        }
    }

    pub(crate) fn set_threshold(&mut self, threshold: VoiceThreshold) {
        self.detector.set_threshold(threshold);
    }

    pub(crate) fn set(&mut self, settings: UnheardSettings) {
        self.settings = settings;
        if settings.alert == Toggle::Off {
            self.forget();
        }
    }

    /// Another cut begins, or will: nothing counted yet, and the alert may
    /// be given again.
    pub(crate) fn new_cut(&mut self) {
        self.forget();
        self.alert = Alert::Armed;
    }

    /// Takes the level of a 10 ms block into account; `silenced` says why
    /// nobody receives it, if it is so.
    pub(crate) fn block(&mut self, level: Level, silenced: Option<Silenced>) -> Option<Unheard> {
        if self.settings.alert == Toggle::Off {
            return None;
        }
        let voice = if self.counts(silenced) {
            self.detector.update(level);
            self.detector.state() == SpeakingState::Speaking
        } else {
            self.detector.silence();
            false
        };
        self.push(voice);
        if self.voiced < ENOUGH || self.alert == Alert::Given {
            return None;
        }
        self.alert = Alert::Given;
        Some(Unheard)
    }

    /// Is this a block where a voice would be lost for someone?
    fn counts(&self, silenced: Option<Silenced>) -> bool {
        self.settings.company == Company::Accompanied
            && match silenced {
                None => false,
                Some(Silenced::Muted) => true,
                Some(Silenced::KeyUp) => self.settings.push_to_talk == Toggle::On,
            }
    }

    fn push(&mut self, voice: bool) {
        let oldest = std::mem::replace(&mut self.window[self.next], voice);
        self.voiced = self.voiced + usize::from(voice) - usize::from(oldest);
        self.next = (self.next + 1) % WINDOW;
    }

    fn forget(&mut self) {
        self.window.fill(false);
        self.voiced = 0;
        self.detector.silence();
    }
}

#[cfg(test)]
mod tests;
