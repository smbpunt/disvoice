//! What a priority speaker does to the others at the listener's (F433 to
//! F438): whom to lower and to which level, and the fade that leads there.
//! Pure types: the fade is counted in samples played, never in frames
//! received, so it goes on while a voice is silent.
//!
//! The gain applies to one source at a time, before its own volume: the
//! interface sounds and the microphone test playback, added to the mix
//! afterwards, never go through it.

use std::collections::BTreeSet;

use disvoice_protocol::{PriorityAttenuation, UserId};

use super::{FRAME_SAMPLES, SAMPLE_RATE};

/// Fade towards a lower level, and of a voice that gets the priority: 0.1 s.
const SHORT_SAMPLES: usize = SAMPLE_RATE as usize / 10;

/// Fade back up once the priority is over (F436): 0.5 s.
const LONG_SAMPLES: usize = SAMPLE_RATE as usize / 2;

/// How a source goes back up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rise {
    /// The priority is over or lowers less (F436).
    Slow,
    /// The voice itself gets the priority, never to be heard lowered (F434):
    /// no longer than it takes to make no step.
    Quick,
}

/// What is lowered at the listener's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Duck {
    /// Nothing: nobody speaks with priority in my channel, or I do (F434).
    #[default]
    Off,
    /// Every voice but those of the priority speakers, the watched shares,
    /// whoever shares them, and the music (F433).
    Others {
        /// Attenuation of the server (F437).
        attenuation: PriorityAttenuation,
        /// The priority speakers, always heard in full (F434).
        except: BTreeSet<UserId>,
    },
}

impl Duck {
    /// Level of this user's voice, from 0 (silent) to 1 (untouched).
    pub(crate) fn voice_level(&self, user: UserId) -> f32 {
        match self {
            Self::Others { except, .. } if except.contains(&user) => 1.0,
            Self::Off | Self::Others { .. } => self.share_level(),
        }
    }

    /// How this user's voice goes back up.
    pub(crate) fn voice_rise(&self, user: UserId) -> Rise {
        match self {
            Self::Others { except, .. } if except.contains(&user) => Rise::Quick,
            Self::Off | Self::Others { .. } => Rise::Slow,
        }
    }

    /// Level of the watched shares and of the music.
    pub(crate) fn share_level(&self) -> f32 {
        match self {
            Self::Off => 1.0,
            Self::Others { attenuation, .. } => (100 - attenuation.percent()) as f32 / 100.0,
        }
    }
}

/// Fade of one source: linear from the level in force when the target
/// changed, so that a change before its end makes no step.
#[derive(Debug, Clone)]
pub(crate) struct Ramp {
    from: f32,
    target: f32,
    /// Samples played since the target changed, up to `length`.
    elapsed: usize,
    length: usize,
}

impl Ramp {
    /// Source already at `level`: heard there from its first sound (F436).
    pub(crate) fn at(level: f32) -> Self {
        Self {
            from: level,
            target: level,
            elapsed: 0,
            length: 0,
        }
    }

    /// Heads for `target` from the current level; already on its way there, it
    /// only ever gets there sooner.
    pub(crate) fn head_for(&mut self, target: f32, rise: Rise) {
        let from = self.level();
        let length = match rise {
            Rise::Slow if target > from => LONG_SAMPLES,
            Rise::Slow | Rise::Quick => SHORT_SAMPLES,
        };
        if target == self.target && self.length - self.elapsed <= length {
            return;
        }
        *self = Self {
            from,
            target,
            elapsed: 0,
            length,
        };
    }

    /// Fades the 20 ms played, interleaved over `channels`.
    pub(crate) fn fade(&mut self, frame: &mut [f32], channels: usize) {
        for sample in frame.chunks_mut(channels) {
            self.advance(1);
            let level = self.level();
            for value in sample {
                *value *= level;
            }
        }
    }

    /// 20 ms played without this source.
    pub(crate) fn skip_frame(&mut self) {
        self.advance(FRAME_SAMPLES);
    }

    fn advance(&mut self, samples: usize) {
        self.elapsed = (self.elapsed + samples).min(self.length);
    }

    /// Level in force, for a source that applies it with its own volume.
    pub(crate) fn level(&self) -> f32 {
        if self.elapsed >= self.length {
            return self.target;
        }
        let progress = self.elapsed as f32 / self.length as f32;
        self.from + (self.target - self.from) * progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn others(percent: u32, except: &[u64]) -> Duck {
        Duck::Others {
            attenuation: PriorityAttenuation::from_percent(percent).unwrap(),
            except: except.iter().copied().map(user).collect(),
        }
    }

    /// Gain of each of the next samples, played by frames of 20 ms.
    fn gains(ramp: &mut Ramp, frames: usize) -> Vec<f32> {
        let mut gains = vec![1.0; frames * FRAME_SAMPLES];
        for frame in gains.chunks_mut(FRAME_SAMPLES) {
            ramp.fade(frame, 1);
        }
        gains
    }

    fn assert_no_step(gains: &[f32], slope: f32) {
        for pair in gains.windows(2) {
            assert!((pair[1] - pair[0]).abs() <= slope + 1e-6, "{pair:?}");
        }
    }

    /// F433, F434, F437: everyone but the priority speakers, and the share.
    #[test]
    fn everyone_is_lowered_but_the_priority_speakers() {
        let duck = others(70, &[1, 2]);
        assert_eq!([1, 2].map(|id| duck.voice_level(user(id))), [1.0, 1.0]);
        assert_eq!(duck.voice_level(user(3)), 0.3);
        assert_eq!(duck.share_level(), 0.3);
        for (percent, level) in [(0, 1.0), (50, 0.5), (100, 0.0)] {
            assert_eq!(others(percent, &[1]).voice_level(user(3)), level);
            assert_eq!(others(percent, &[1]).share_level(), level);
        }
        assert_eq!(Duck::Off.voice_level(user(3)), 1.0);
        assert_eq!(Duck::Off.share_level(), 1.0);
    }

    /// F436: exactly 0.1 s down and 0.5 s up, linear, target included.
    #[test]
    fn the_fade_lasts_100_ms_down_and_500_ms_up() {
        let mut ramp = Ramp::at(1.0);
        ramp.head_for(0.3, Rise::Slow);
        let down = gains(&mut ramp, 6);
        assert_no_step(&down, 0.7 / 4_800.0);
        assert!((down[0] - 1.0).abs() < 2e-4);
        assert!((down[2_399] - 0.65).abs() < 1e-5);
        assert!(down[4_798] > 0.3);
        assert!(down[4_799..].iter().all(|gain| *gain == 0.3));

        ramp.head_for(1.0, Rise::Slow);
        let up = gains(&mut ramp, 26);
        assert_no_step(&up, 0.7 / 24_000.0);
        assert!((up[11_999] - 0.65).abs() < 1e-5);
        assert!(up[23_998] < 1.0);
        assert!(up[23_999..].iter().all(|gain| *gain == 1.0));
    }

    /// F436: a change before the end starts from the level in force.
    #[test]
    fn a_change_midway_starts_from_the_current_level() {
        let mut ramp = Ramp::at(1.0);
        ramp.head_for(0.0, Rise::Slow);
        let mut heard = gains(&mut ramp, 2);
        assert!((heard[1_919] - 0.6).abs() < 1e-5);
        ramp.head_for(1.0, Rise::Slow);
        heard.extend(gains(&mut ramp, 26));
        assert_no_step(&heard, 1.0 / 4_800.0);
        assert!((heard[1_920] - 0.6).abs() < 1e-4);
        assert_eq!(heard.last(), Some(&1.0));
    }

    /// The same target said again does not start the fade over.
    #[test]
    fn the_same_target_does_not_restart_the_fade() {
        let mut ramp = Ramp::at(1.0);
        ramp.head_for(0.3, Rise::Slow);
        gains(&mut ramp, 3);
        ramp.head_for(0.3, Rise::Slow);
        assert_eq!(gains(&mut ramp, 2).last(), Some(&0.3));
    }

    /// F434: a voice that gets the priority is back in full in 0.1 s, even on
    /// its slow way up already.
    #[test]
    fn a_voice_that_gets_the_priority_rises_quickly() {
        let duck = others(70, &[1]);
        assert_eq!(duck.voice_rise(user(1)), Rise::Quick);
        assert_eq!(duck.voice_rise(user(2)), Rise::Slow);
        assert_eq!(Duck::Off.voice_rise(user(1)), Rise::Slow);

        let mut ramp = Ramp::at(0.0);
        ramp.head_for(1.0, Rise::Slow);
        let mut heard = gains(&mut ramp, 2);
        ramp.head_for(1.0, Rise::Quick);
        heard.extend(gains(&mut ramp, 5));
        assert_no_step(&heard, 1.0 / 4_800.0);
        assert_eq!(heard.last(), Some(&1.0));
    }

    /// F436: time passes without the source as with it.
    #[test]
    fn the_fade_goes_on_without_sound() {
        let (mut silent, mut heard) = (Ramp::at(1.0), Ramp::at(1.0));
        silent.head_for(0.3, Rise::Slow);
        heard.head_for(0.3, Rise::Slow);
        for _ in 0..6 {
            assert_eq!(silent.level(), heard.level());
            silent.skip_frame();
            gains(&mut heard, 1);
        }
        assert_eq!(silent.level(), 0.3);
    }

    /// Both ears of a stereo frame get the same gain, at the same pace.
    #[test]
    fn a_stereo_frame_fades_at_the_same_pace() {
        let (mut mono, mut stereo) = (Ramp::at(1.0), Ramp::at(1.0));
        mono.head_for(0.3, Rise::Slow);
        stereo.head_for(0.3, Rise::Slow);
        let expected = gains(&mut mono, 1);
        let mut frame = vec![1.0; 2 * FRAME_SAMPLES];
        stereo.fade(&mut frame, 2);
        for (pair, gain) in frame.chunks(2).zip(expected) {
            assert_eq!(pair, [gain, gain]);
        }
    }
}
