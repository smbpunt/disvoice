//! Scenes of the lowering tests: who sends what, and the gain found in what
//! is played.

use std::ops::Range;

use disvoice_protocol::PriorityAttenuation;

use super::super::*;
use crate::audio::duck::Duck;

/// Samples per millisecond.
pub(super) const MS: usize = 48;

/// Longest time between an order and what the speaker plays, in samples:
/// what is already queued, and the frame in progress.
pub(super) const LAG: usize = 40 * MS;

/// What the sources send, in frames of 20 ms.
pub(super) const FRAMES: usize = 150;

/// Priority speakers of the scenes, and someone else.
pub(super) const ALICE: u64 = 1;
pub(super) const BOB: u64 = 2;
pub(super) const CAROL: u64 = 3;

/// Way in of a source.
#[derive(Debug, Clone, Copy)]
pub(super) enum Lane {
    Voice,
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    Share,
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    Music,
}

/// Someone who sends a sine, during `spans` (in frames).
#[derive(Clone)]
pub(super) struct Source {
    pub(super) user: UserId,
    pub(super) lane: Lane,
    pub(super) packets: Vec<Arc<[u8]>>,
    pub(super) spans: Vec<Range<usize>>,
}

impl Source {
    pub(super) fn voice(id: u64, frequency: f32) -> Self {
        let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
        let signal = sine_at(frequency, 0.2, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
        let frames = signal.as_chunks::<FRAME_SAMPLES>().0.iter();
        Self {
            user: user(id),
            lane: Lane::Voice,
            packets: frames
                .map(|frame| Arc::from(encoder.encode(frame).unwrap()))
                .collect(),
            spans: std::iter::once(0..FRAMES).collect(),
        }
    }

    pub(super) fn during(self, spans: &[Range<usize>]) -> Self {
        let spans = spans.to_vec();
        Self { spans, ..self }
    }
}

pub(super) struct Scene {
    rig: Rig,
    sources: Vec<Source>,
    frame: usize,
    /// Without it, the orders to lower are not given.
    lowering: bool,
    /// Amplitude of what the microphone captures.
    pub(super) mic: f32,
}

impl Scene {
    pub(super) fn send(&self, command: Command) {
        self.rig.commands.send(command).unwrap();
    }

    /// The shares among the sources are heard, at this volume.
    pub(super) fn hear_shares(&self, volume: UserVolume) {
        let sources = self.sources.iter();
        let shares = sources.filter(|source| matches!(source.lane, Lane::Share));
        let heard = HeardShares::new(shares.map(|source| (source.user, volume)));
        self.send(Command::Shares(heard));
    }

    pub(super) fn duck(&self, duck: Duck) {
        if self.lowering {
            self.send(Command::Duck(duck));
        }
    }

    /// Plays up to `ms` since the start of the scene.
    pub(super) fn play_to(&mut self, ms: usize) {
        while self.frame < ms / 20 {
            for source in &self.sources {
                if !source.spans.iter().any(|span| span.contains(&self.frame)) {
                    continue;
                }
                let rtp_time = (self.frame * FRAME_SAMPLES) as u64;
                let payload = Arc::clone(&source.packets[self.frame]);
                let lane = match source.lane {
                    Lane::Voice => &self.rig.incoming,
                    Lane::Share => &self.rig.share,
                    Lane::Music => {
                        let frame = MusicFrame { rtp_time, payload };
                        self.rig.music.try_send(frame).unwrap();
                        continue;
                    }
                };
                let frame = IncomingFrame {
                    user_id: source.user,
                    rtp_time,
                    payload,
                };
                lane.try_send(frame).unwrap();
            }
            let mic = sine_at(500.0, self.mic, BLOCK_SAMPLES, SAMPLE_RATE);
            self.rig.tick(&mic);
            self.rig.tick(&mic);
            self.frame += 1;
        }
    }
}

/// What is played with these settings, the shares at 100 %.
pub(super) fn played(
    settings: AudioSettings,
    sources: &[Source],
    lowering: bool,
    script: impl Fn(&mut Scene),
) -> Vec<f32> {
    let mut scene = Scene {
        rig: rig(settings, SAMPLE_RATE, 2),
        sources: sources.to_vec(),
        frame: 0,
        lowering,
        mic: 0.0,
    };
    scene.hear_shares(UserVolume::NORMAL);
    script(&mut scene);
    scene.rig.played
}

/// What is played with the priority, then without.
pub(super) fn both(sources: &[Source], script: impl Fn(&mut Scene)) -> (Vec<f32>, Vec<f32>) {
    let play = |lowering| played(plain_settings(), sources, lowering, &script);
    (play(true), play(false))
}

pub(super) fn others(percent: u32, except: &[u64]) -> Duck {
    Duck::Others {
        attenuation: PriorityAttenuation::from_percent(percent).unwrap(),
        except: except.iter().copied().map(user).collect(),
    }
}

/// Gain applied to `full`, wherever it is loud enough to tell: above a quarter
/// of its peak.
pub(super) struct Gains(pub(super) Vec<(usize, f32)>);

impl Gains {
    pub(super) fn of((lowered, full): &(Vec<f32>, Vec<f32>)) -> Self {
        assert_eq!(lowered.len(), full.len());
        let peak = full.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
        let gains: Vec<(usize, f32)> = lowered
            .iter()
            .zip(full)
            .enumerate()
            .filter(|(_, (_, full))| full.abs() > peak / 4.0)
            .map(|(index, (lowered, full))| (index, lowered / full))
            .collect();
        assert!(gains.len() > 10_000, "nothing to compare: {}", gains.len());
        Self(gains)
    }

    /// `level` all along `range` (in samples).
    pub(super) fn assert_level(&self, range: Range<usize>, level: f32) {
        let mut heard = 0;
        for (index, gain) in self.0.iter().filter(|(index, _)| range.contains(index)) {
            assert!((gain - level).abs() < 1e-3, "{gain} at {index}");
            heard += 1;
        }
        assert!(heard > 100, "nothing heard in {range:?}");
    }

    /// Straight from `from` to `to` in `ms`, after an order given at `at`
    /// (in ms); returns the first sample at `to`.
    pub(super) fn assert_fade(&self, at: usize, (from, to): (f32, f32), ms: usize) -> usize {
        let at = at * MS;
        let slope = (to - from) / (ms * MS) as f32;
        let start = self
            .0
            .iter()
            .find(|(index, gain)| *index >= at && (gain - from).abs() > 2.0 * slope.abs())
            .expect("a fade")
            .0;
        assert!(start - at <= LAG, "fade {} ms late", (start - at) / MS);
        let end = start + ms * MS;
        for (index, gain) in &self.0 {
            if (start..end).contains(index) {
                let expected = from + slope * (index - start) as f32;
                assert!((gain - expected).abs() < 0.01, "{gain} at {index}");
            }
        }
        end
    }

    /// No jump beyond the steepest fade allowed.
    pub(super) fn assert_no_step(&self, slope: f32) {
        for pair in self.0.windows(2) {
            let [(before, first), (after, second)] = pair else {
                continue;
            };
            let allowed = slope * (after - before) as f32 + 1e-5;
            assert!((second - first).abs() <= allowed, "step at {after}");
        }
    }
}

/// `lowered` is `full` where only `voice` went down to 30 %.
pub(super) fn assert_only_lowered(lowered: &[f32], full: &[f32], voice: &[f32]) {
    for index in 0..full.len() {
        let expected = full[index] - 0.7 * voice[index];
        let gap = (lowered[index] - expected).abs();
        assert!(gap < 1e-4, "{gap} at {index}");
    }
}
