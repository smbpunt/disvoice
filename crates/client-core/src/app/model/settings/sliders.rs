//! Sliders of the settings and of the screens (R6): value, click, drag, arrow
//! and release. A value applies at once and is saved on release; those that
//! hold for everyone are sent instead ([`playback`](super::super::playback)).

use super::super::super::intent::{Slider, Step, TrackPoint};
use super::super::super::panels::Panel;
use super::super::super::playback::ListenVolume;
use super::super::super::sliders;
use super::super::super::states::ServerStates;
use super::super::super::voice_volume::VoiceVolume;
use super::super::AppModel;
use crate::app::command::Command;
use crate::audio::{CueVolume, MicGain, UserVolume, VoiceThreshold};
use crate::media::VideoId;

/// Slider held during a click or drag (R6) and its value at
/// press: saving waits for the release.
#[derive(Debug, Clone, Copy)]
pub(in super::super) struct Grip {
    slider: Slider,
    start: f32,
    /// Volume the next share would have started at: moved with that of any
    /// share (F463).
    share_volume: UserVolume,
}

impl AppModel {
    /// Current value of a slider; `None` for a user without an open
    /// card.
    pub(crate) fn slider_value(&self, slider: Slider) -> Option<f32> {
        match slider {
            Slider::Threshold => Some(self.prefs.audio.threshold.dbfs()),
            Slider::Gain => Some(self.prefs.audio.gain.db()),
            Slider::CueVolume => Some(f32::from(self.prefs.audio.cue_volume.percent())),
            Slider::ShareVolume(sharer) => {
                let watched = self.share.watched.get(VideoId::share(sharer))?;
                Some(f32::from(watched.volume.percent()))
            }
            Slider::PlaybackVolume => Some(f32::from(self.prefs.playback_volume.percent())),
            Slider::VoiceVolume => Some(f32::from(self.prefs.voice_volume.percent())),
            Slider::Shared(shared) => self.playback.held_value(shared),
            Slider::UserVolume(user) => {
                let Some(Panel::MemberCard(card)) = &self.panel else {
                    return None;
                };
                let slot = self.slot(card.server)?;
                (card.user == user)
                    .then(|| f32::from(self.prefs.volume(&slot.saved.address, user).percent()))
            }
        }
    }

    /// Click or drag on a slider's bar (R6): the value under this
    /// point applies right away (the sound follows), without being saved.
    /// The first point of a press keeps the starting value; another
    /// slider left held (lost release) is saved first.
    pub(in super::super) fn slide(
        &mut self,
        slider: Slider,
        point: TrackPoint,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Slider::Shared(shared) = slider {
            self.hold_shared(shared, sliders::value_at(slider, point), states);
            return Vec::new();
        }
        let Some(current) = self.slider_value(slider) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        if self.grip.map(|grip| grip.slider) != Some(slider) {
            commands = self.release_grip();
            self.grip = Some(Grip {
                slider,
                start: current,
                share_volume: self.prefs.audio.share_volume,
            });
        }
        let value = sliders::value_at(slider, point);
        if value != current {
            self.set_slider(slider, value);
        }
        commands
    }

    /// Button released (R6): a single write, with the last value,
    /// if it differs from the press one.
    pub(in super::super) fn release_slider(
        &mut self,
        slider: Slider,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Slider::Shared(shared) = slider {
            return self.release_shared(shared, states);
        }
        match self.grip {
            Some(grip) if grip.slider == slider => self.release_grip(),
            Some(_) | None => Vec::new(),
        }
    }

    /// Arrow on a slider that has the keyboard (F528).
    pub(in super::super) fn step_slider(
        &mut self,
        slider: Slider,
        step: Step,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Slider::Shared(shared) = slider {
            return self.step_shared(shared, step, states);
        }
        let Some(current) = self.slider_value(slider) else {
            return Vec::new();
        };
        let mut commands = self.release_grip();
        let value = sliders::stepped(slider, current, step);
        if value != current {
            self.set_slider(slider, value);
            commands.push(self.save_audio());
        }
        commands
    }

    fn release_grip(&mut self) -> Vec<Command> {
        let Some(grip) = self.grip.take() else {
            return Vec::new();
        };
        let unchanged = self.slider_value(grip.slider) == Some(grip.start)
            && self.prefs.audio.share_volume == grip.share_volume;
        if unchanged {
            Vec::new()
        } else {
            vec![self.save_audio()]
        }
    }

    /// Places a slider, without saving it; an out-of-bounds value is
    /// ignored.
    fn set_slider(&mut self, slider: Slider, value: f32) {
        match slider {
            Slider::Threshold => {
                if let Ok(threshold) = VoiceThreshold::from_dbfs(value) {
                    self.prefs.audio.threshold = threshold;
                }
            }
            Slider::Gain => {
                if let Ok(gain) = MicGain::from_db(value) {
                    self.prefs.audio.gain = gain;
                }
            }
            Slider::CueVolume => {
                if let Ok(volume) = CueVolume::from_percent(percent(value)) {
                    self.prefs.audio.cue_volume = volume;
                }
            }
            Slider::ShareVolume(sharer) => {
                if let Ok(volume) = UserVolume::from_percent(percent(value))
                    && let Some(watched) = self.share.watched.get_mut(VideoId::share(sharer))
                {
                    watched.volume = volume;
                    // Where the next share watched starts (F463).
                    self.prefs.audio.share_volume = volume;
                }
            }
            Slider::PlaybackVolume => {
                if let Ok(volume) = ListenVolume::from_percent(percent(value)) {
                    self.prefs.playback_volume = volume;
                }
            }
            // Never applied here: `hold_shared`.
            Slider::Shared(_) => {}
            Slider::VoiceVolume => {
                if let Ok(volume) = VoiceVolume::from_percent(percent(value)) {
                    self.prefs.voice_volume = volume;
                }
            }
            Slider::UserVolume(user) => {
                let Some(Panel::MemberCard(card)) = &self.panel else {
                    return;
                };
                let Some(address) = self
                    .slot(card.server)
                    .map(|slot| slot.saved.address.clone())
                else {
                    return;
                };
                if let Ok(volume) = UserVolume::from_percent(percent(value))
                    && card.user == user
                {
                    self.prefs.set_volume(&address, user, volume);
                }
            }
        }
    }
}

/// Percentage of a slider; the rounding of a value already bounded by the
/// track fits in a `u16`, validation is done by the caller.
fn percent(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}
